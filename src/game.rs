//! Core turn engine (mirrors civvis/game.py — same mechanics and action protocol).
use crate::shared_sort::SharedSort;
use serde::ser::SerializeMap;
#[cfg(test)]
mod favor_migration_tests;
mod host_policy_windows;
#[cfg(test)]
mod host_trade_tests;
mod native_settlement_loyalty;
mod player_view;
pub use host_policy_windows::HostPolicyWindow;
pub use native_settlement_loyalty::NativeSettlementPressure;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::Arc;

use crate::idmap::IdMap;
use crate::leader_roster;
use crate::name::{AsName, Name};
use crate::parallel::WorkPool;
use crate::pedia::title as pretty;
use crate::rng::Rng;
use crate::rules::{
    building_yield_effect_key, grant_ability_effect_key, unit_purchase_discount_effect_key,
    volcanic_soil_valid_terrain, AgendaSpec, BuildingSpec, DifficultySpec, DisasterDamage,
    DisasterSpec, FutureTreeLayout, ModifierCollection, ModifierContext, ResourceIndustryEffects,
    Rules, SpeedSpec, Yields, ERA_NAMES,
};
use crate::specmap::SpecMap;

use crate::setup::{
    BaseRuleset, FutureEra, GameSpeed, MapPoles, MapScript, MapSize, MapTopology, TacticsRules,
    TurnStructure,
};
use crate::world::{
    DistrictFoundation, RememberedTile, SharedSight, Tile, TileBits, TileMemory, WorldMap,
};
use crate::{hex, mapgen, Pos};

pub use crate::leader_roster::LeaderPool;

/// The civilizations this ruleset can seat, in seating order. A stock lobby
/// seats majors straight down this list, so it must be at least as long as the
/// largest major count any map size offers — Huge tops out at twenty — or two
/// seats end up sharing a leader, an ability and a unique.
///
/// The order is fixed history: seat *i* of a game nobody customised has been
/// `CIV_NAMES[i]` since the first seed, so new civilizations are appended and
/// never inserted.
pub const CIV_NAMES: [&str; 105] = [
    "Rome",
    "Egypt",
    "Greece",
    "China",
    "Sumeria",
    "Aztec",
    "Nubia",
    "Scythia",
    "England",
    "Germany",
    "Russia",
    "Korea",
    "Maya",
    "Mali",
    "Phoenicia",
    "Byzantium",
    "Zulu",
    "Gaul",
    "Kongo",
    "Vietnam",
    "Brazil",
    "France",
    "Spain",
    "Portugal",
    "Netherlands",
    "Sweden",
    "Norway",
    "Denmark",
    "Poland",
    "Hungary",
    "Austria",
    "Bohemia",
    "Scotland",
    "Ireland",
    "Switzerland",
    "Venice",
    "Serbia",
    "Bulgaria",
    "Lithuania",
    "Ukraine",
    "Finland",
    "Romania",
    "Novgorod",
    "Prussia",
    "Catalonia",
    "Gujarat",
    "Assyria",
    "Persia",
    "Media",
    "Manchuria",
    "Lydia",
    "Parthia",
    "Sogdiana",
    "Ottomans",
    "Arabia",
    "Israel",
    "Armenia",
    "Georgia",
    "Timurids",
    "Kazakh",
    "Bactria",
    "Ethiopia",
    "Axum",
    "Morocco",
    "Numidia",
    "Songhai",
    "Ghana",
    "Benin",
    "Ashanti",
    "Swahili",
    "Great Zimbabwe",
    "Buganda",
    "Oyo",
    "Tuareg",
    "Madagascar",
    "India",
    "Japan",
    "Mongolia",
    "Tibet",
    "Nepal",
    "Kalinga",
    "Chola",
    "Bengal",
    "Maratha",
    "Khmer",
    "Siam",
    "Burma",
    "Majapahit",
    "Champa",
    "America",
    "Canada",
    "Pueblo",
    "Comanche",
    "Sioux",
    "Inca",
    "Muisca",
    "Mapuche",
    "Argentina",
    "Australia",
    "Maori",
    "Babylon",
    "Cree",
    "Gran Colombia",
    "Indonesia",
    "Macedon",
];

/// All fifty civilizations shipped by Civilization VI and its official DLC.
/// Keep the names in [`CIV_NAMES`] order: deterministic non-random callers
/// have always relied on the head of that list.
pub const CIV6_LEADER_POOL: [&str; 50] = [
    "Rome",
    "Egypt",
    "Greece",
    "China",
    "Sumeria",
    "Aztec",
    "Nubia",
    "Scythia",
    "England",
    "Germany",
    "Russia",
    "Korea",
    "Maya",
    "Mali",
    "Phoenicia",
    "Byzantium",
    "Zulu",
    "Gaul",
    "Kongo",
    "Vietnam",
    "Brazil",
    "France",
    "Spain",
    "Portugal",
    "Netherlands",
    "Sweden",
    "Norway",
    "Poland",
    "Hungary",
    "Scotland",
    "Persia",
    "Ottomans",
    "Arabia",
    "Georgia",
    "Ethiopia",
    "India",
    "Japan",
    "Mongolia",
    "Khmer",
    "America",
    "Canada",
    "Inca",
    "Mapuche",
    "Australia",
    "Maori",
    "Babylon",
    "Cree",
    "Gran Colombia",
    "Indonesia",
    "Macedon",
];
/// Every city-state identity this ruleset knows. Every seat needs its own
/// entry here — two city-states sharing a name would share an identity, and so
/// would a city-state sharing one with a civilization or with a city that
/// civilization can found. Append only: a city-state's index is its identity
/// in a saved game.
///
/// This list is *identity*, not placement. Seating order lives in
/// `data/city_states.json`, which puts Civilization VI's own forty-eight
/// city-states first so an ordinary game draws only from the shipped roster
/// and the extra names are reached only by the largest maps. Four entries here
/// (Carthage, Stockholm, Seoul, Amsterdam) were city-states in earlier
/// versions of the game and became playable capitals; they keep their indices
/// so old saves still resolve, and seat after the shipped forty-eight.
pub const CITY_STATE_NAMES: [&str; 182] = [
    "Kabul",
    "Geneva",
    "Carthage",
    "Hattusa",
    "Mohenjo-Daro",
    "Yerevan",
    "Zanzibar",
    "Auckland",
    "Valletta",
    "Vilnius",
    "Stockholm",
    "Kandy",
    "Jerusalem",
    "Brussels",
    "Preslav",
    "Antananarivo",
    "Seoul",
    "Amsterdam",
    "Akragas",
    "Gela",
    "Tarentum",
    "Croton",
    "Kos",
    "Knidos",
    "Pergamon",
    "Sinope",
    "Massalia",
    "Emporion",
    "Cyrene",
    "Leptis Magna",
    "Thapsus",
    "Malaca",
    "Palmyra",
    "Petra",
    "Ebla",
    "Kadesh",
    "Alalakh",
    "Qatna",
    "Emar",
    "Nuzi",
    "Sicyon",
    "Orchomenus",
    "Tiryns",
    "Megara",
    "Chalcis",
    "Eretria",
    "Dodona",
    "Elis",
    "Capua",
    "Tarquinia",
    "Veii",
    "Perusia",
    "Ancona",
    "Ragusa",
    "Amalfi",
    "Pisa",
    "Lubeck",
    "Rostock",
    "Wismar",
    "Riga",
    "Reval",
    "Visby",
    "Bruges",
    "Ghent",
    "Antwerp",
    "Soest",
    "Bamberg",
    "Goslar",
    "Ulm",
    "Basel City",
    "Sankt Gallen City",
    "Zurich City",
    "Bergen City",
    "Trondheim",
    "Wisby",
    "Elsinore",
    "Malmo",
    "Turku City",
    "Abo",
    "Narva",
    "Derbent",
    "Tanais",
    "Chersonesos",
    "Phanagoria",
    "Sarkel",
    "Itil",
    "Bolghar",
    "Suzdal",
    "Merv City",
    "Balasagun",
    "Talas",
    "Osh",
    "Kashgar",
    "Khotan",
    "Turfan",
    "Dunhuang",
    "Pagan City",
    "Pegu City",
    "Malacca",
    "Brunei",
    "Aceh",
    "Palembang",
    "Makassar",
    "Ternate",
    "Tidore",
    "Hoi An City",
    "Luang Prabang",
    "Vientiane",
    "Ayutthaya City",
    "Pattani",
    "Kedah",
    "Manila",
    "Cebu",
    "Ryukyu",
    "Naha",
    "Hakodate",
    "Sakai City",
    "Hakata City",
    "Kamakura City",
    "Dazaifu",
    "Gao City",
    "Kano",
    "Katsina",
    "Zaria",
    "Sokoto",
    "Ife",
    "Nri",
    "Bonny",
    "Cabinda",
    "Ndongo",
    "Adal",
    "Zeila",
    "Berbera",
    "Mogadishu",
    "Barawa",
    "Merca",
    "Cahokia",
    "Poverty Point",
    "Chaco",
    "Mesa Verde",
    "Taos",
    "Zuni",
    "Hopi",
    "Acoma",
    "Kabah",
    "Monte Alban",
    "El Tajin",
    "Cholula",
    "Chan Chan",
    "Chavin",
    "Akkad",
    "Anshan",
    "Armagh",
    "Ayutthaya",
    "Bandar Brunei",
    "Bologna",
    "Buenos Aires",
    "Caguana",
    "Cardiff",
    "Chinguetti",
    "Fez",
    "Granada",
    "Hong Kong",
    "Hunza",
    "Johannesburg",
    "Kumasi",
    "La Venta",
    "Lahore",
    "Mexico City",
    "Mitla",
    "Muscat",
    "Nalanda",
    "Nan Madol",
    "Nazca",
    "Ngazargamu",
    "Rapa Nui",
    "Samarkand",
    "Singapore",
    "Taruga",
    "Vatican City",
    "Venice",
    "Wolin",
];

// The city-name tables live in `src/game/city_names.rs`: 1,895 lines of
// content with no rules in it, which had been adding a conflict surface to
// every edit near the top of this file. See that file's header for the
// commit that claimed to move them and did not.
mod city_names;
use city_names::city_names;

#[cfg(test)]
mod city_name_tests;

#[cfg(test)]
mod seating_tests;

#[cfg(test)]
mod space_project_cost_tests;

#[cfg(test)]
mod era_cost_tests;

#[cfg(test)]
mod modifier_attachment_tests;

#[cfg(test)]
mod rival_mod_rules_tests;

#[cfg(test)]
mod domestic_tourist_tests;

#[cfg(test)]
mod military_power_tests;

/// Put `district` on a free tile of a test city and register it.
///
/// One copy for the whole repository: `src/ai/advanced/tests.rs` carried a
/// byte-identical `install_ai_test_district` until 2026-08-27.
#[cfg(test)]
pub(crate) fn install_test_district(game: &mut Game, city: u32, district: &str) -> Pos {
    let center = game.cities[&city].pos;
    let position = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            *position != center
                && game.map.tiles[position].district.is_none()
                && game.map.tiles[position].wonder.is_none()
                && game.map.tiles[position].improvement.is_none()
        })
        .expect("test city has an unused district tile");
    let tile = game.map.tiles.get_mut(&position).unwrap();
    tile.district = Some(Name::new(district));
    tile.pillaged = false;
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(Name::new(district), position);
    position
}

#[cfg(test)]
pub(crate) fn vacate_land_combat_purchase_slot(game: &mut Game, player: usize, city: u32) {
    let center = game.cities[&city].pos;
    let blocker = game.unit_ids_at(center).iter().find(|unit| {
        let unit = &game.units[unit];
        let spec = &game.rules.units[unit.kind];
        unit.owner == player
            && spec.class == "military"
            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
    });
    if let Some(unit) = blocker {
        let destination =
            game.nbrs(center)
                .into_iter()
                .find(|position| {
                    game.map.get(*position).is_some_and(|tile| {
                        game.rules.is_passable(tile) && !game.rules.is_water(tile)
                    }) && game.unit_ids_at(*position).is_empty()
                })
                .expect("test city has an open adjacent land-combat slot");
        game.relocate(*unit, destination);
    }
}

pub mod adjacency;
pub mod quests;

mod actions;
mod city;
pub(crate) use city::{BuildingYieldTable, CITY_WORK_RANGE};
/// The World Congress: resolutions, emergencies, votes and favor. See
/// `game/congress.rs`.
mod congress;
mod defending_district;
mod pos_map;
pub use defending_district::DefendingDistrict;
#[cfg(test)]
pub(crate) mod defending_district_tests;
/// Espionage: spies, missions, promotions and counterspies. See
/// `game/espionage.rs`.
mod espionage;
/// Experience: what a unit earns from fights and from exploring. See
/// `game/experience.rs`.
mod experience;
/// Great People: points, offers, activation, patronage and effects. See
/// `game/great_people.rs`.
mod government_legacies;
mod great_people;
mod growth;
mod hidden_future_tree;
mod policy_ledger;
pub(crate) use hidden_future_tree::SeatResearchBelief;
mod research_quotes;
mod route_avoidance;
mod route_frontier;
pub(crate) use route_avoidance::RouteReach;

/// Amenities: luxuries, required and local amenities, war weariness. See
/// `game/amenities.rs`.
mod amenities;
pub(crate) use amenities::AmenityRuleTables;
/// Barbarians: camps, raids, scouts, and clearing a camp. See
/// `game/barbarians.rs`.
mod barbarians;
pub use barbarians::BarbRaidStage;
/// Battle board: the engine reads `ai/advanced/fight_model` takes once per fight.
/// See `game/battle_board.rs`.
mod battle_board;
/// Boosts: eurekas and inspirations, their triggers and progress, and tree
/// completion. See `game/boosts.rs`.
mod boosts;
/// What a city's next tile costs in Culture. See `game/border_price.rs`.
mod border_price;
/// Borders: border growth, its culture cost, and culture bombs. See
/// `game/borders.rs`.
mod borders;
/// City capture: capturing, transferring, keeping, razing and liberating a
/// city, and the grievances each fate incurs. See `game/city_capture.rs`.
mod city_capture;
/// City-states: envoys, suzerainty, levies, and city-state bonuses. See
/// `game/city_states.rs`.
mod city_states;
/// Combat: attack range and reach, strength and bonuses, city strikes, XP
/// and promotions. See `game/combat.rs`.
mod combat;
mod combat_forecast;
/// Combat Strength lost to an unpaid fuel bill. See `game/fuel_shortage.rs`.
mod fuel_shortage;
/// The generals and admirals of a live board. See `game/great_commanders.rs`.
mod great_commanders;
/// What an Envoy costs in Influence. See `game/influence.rs`.
mod influence;
/// One step of a board cache key's fold. See `game/key_mix.rs`.
mod key_mix;
pub use great_commanders::{GreatCommander, Leads};
/// What Australia and Brazil get out of Appeal, and Pedro's Great Person
/// refund. See `game/leader_appeal.rs`.
mod leader_appeal;
/// Leaders' own Combat Strength. See `game/leader_combat.rs`.
mod leader_combat;
/// Civilizations' own Housing and Amenities. See `game/leader_comforts.rs`.
mod leader_comforts;
/// What China, Phoenicia, Sweden, Byzantium and Lincoln are given for what they
/// build. See `game/leader_grants.rs`.
mod leader_grants;
/// Kongo's and Poland's traits on Great Works, Great People, policy slots and
/// borders. See `game/leader_great_works.rs`.
mod leader_great_works;
mod leader_india;
/// What Macedon learns from conquest, and Arabia's Prophet, Science and worship
/// building. See `game/leader_learning.rs`.
mod leader_learning;
/// What leaders add toward one kind of build. See `game/leader_production.rs`.
mod leader_production;
/// What Mongolia's, Eleanor's, Lautaro's, Mvemba's and Cyrus's traits do in
/// other civilizations' cities. See `game/leader_reach.rs`.
mod leader_reach;
/// The parts of eight leaders' traits that were still missing. See
/// `game/leader_remainders.rs`.
mod leader_remainders;
/// Caesar's, the Varangian Harald's and Victoria's rewards for war, levies and
/// new continents. See `game/leader_spoils.rs`.
mod leader_spoils;
/// What Cyrus, Chandragupta, Robert the Bruce and Curtin gain for the ten turns
/// after a war begins. See `game/leader_wars.rs`.
mod leader_wars;
/// Rivals' policy cards a live host has shown. See `game/previewed_cards.rs`.
mod previewed_cards;
pub use combat_forecast::CombatForecast;
pub use previewed_cards::PreviewedCard;
/// Combat ledger: units each player killed and lost in combat, civilians it
/// took and lost. See `game/combat_ledger.rs`.
mod combat_ledger;
pub use combat_ledger::{
    edge_bin, online_equivalent_turn, CombatLedger, EdgeCell, EdgeLedger, EdgeTable, EDGE_BINS,
    EDGE_SIDES, EDGE_TURN_BUCKETS,
};
/// Completion: finishing a city's item, wonder effects, and placing new
/// units. See `game/completion.rs`.
mod completion;
/// The surcharge on the world's CO2 for the forest it has lost. See
/// `game/deforestation.rs`.
mod deforestation;
/// Disasters and climate: natural disasters and their damage, climate
/// change and sea level, reactor accidents. See `game/disasters.rs`.
mod disasters;
/// Forest and jungle fires: ignite, spread, burn out and regrow. See
/// `game/fires.rs`.
mod fires;
pub use fires::{Fire, FireKind};
/// Black swans: events nothing in the world saw coming, struck by hand, and
/// what of them goes on turn after turn. See `game/black_swan.rs`.
mod black_swan;
/// The Religious, Nuclear and Betrayal Emergencies. See
/// `game/emergencies.rs`.
mod emergencies;
/// The follower beliefs India gains from religions that are not a city's
/// majority. See `game/follower_beliefs.rs`.
mod follower_beliefs;
pub use emergencies::EmergencyMarks;
pub(crate) use emergencies::{emergency_is_a_war, emergency_is_aid};
/// What a nuclear detonation does to one tile of ground. See
/// `game/nuclear_blast.rs`.
mod nuclear_blast;
pub use black_swan::{BlackSwan, BlackSwanKind};
/// Embarkation: embarked units and their strength. See
/// `game/embarkation.rs`.
mod embarkation;
/// Eras: historic moments, era score, dedications and golden ages. See
/// `game/eras.rs`.
mod eras;
/// Goody huts: tribal villages, meteor sites, and their rewards. See
/// `game/goody_huts.rs`.
mod goody_huts;
/// Healing: heal rates, healing locations and Holy Waters. See
/// `game/healing.rs`.
mod healing;
/// Housing: a city's housing, its sources, and its effect on growth. See
/// `game/housing.rs`.
mod housing;
/// Loyalty: city loyalty, its pressures and effects, and Free Cities. See
/// `game/loyalty.rs`.
mod loyalty;
pub(crate) use loyalty::{LoyaltyEmpireCtx, SpeculativeLoyaltyBounds};
/// Modifiers: government and policy effects, and attached modifiers. See
/// `game/modifiers.rs`.
mod modifiers;
/// Monopolies and Corporations: resource counts, industries, corporations,
/// products and monopoly bonuses. See `game/monopolies.rs`.
mod monopolies;
/// The Moon: deposits, ores and mass drivers. See `game/moon.rs`.
mod moon;
/// Movement: step costs, movement points, traversal, entering and stopping,
/// and borders. See `game/movement.rs`.
mod movement;
pub(crate) use movement::MovementTables;
/// Pathfinding: unit routes, route steps, movement relaxation, reach and
/// flow fields. See `game/pathfinding.rs`.
mod pathfinding;
/// Policy cards: government slots, fitting and pruning a deck, and the cards
/// available. See `game/policy_cards.rs`.
mod policy_cards;
mod policy_unlock;
pub use policy_unlock::PolicyClock;
/// City power: demand, supply, renewables, and powered yields. See
/// `game/power.rs`.
mod power;
pub(crate) use power::terrestrial_laser_key;
pub use power::TERRESTRIAL_LASER_POWER;
/// Religion: pantheons, founding, beliefs, followers, theological combat.
/// See `game/religion.rs`.
mod religion;
pub use religion::ObservedCityFaith;
/// What a Great Work pays beyond its kind's flat rate: Art Museum repeats and
/// theming, and the works worth more than others. See `game/art_museum.rs`.
mod art_museum;
/// What a city's religion presses on its neighbours each turn. See
/// `game/passive_pressure.rs`.
mod passive_pressure;
/// The extra units a computer player opens with. See `game/start_units.rs`.
mod start_units;
/// Strategic resources: connections, per-turn income, stockpiles. See
/// `game/strategic_resources.rs`.
mod strategic_resources;
/// Villages and Barbarian Outposts that borders reach. See
/// `game/swallowed_sites.rs`.
mod swallowed_sites;
/// Tourism and Great Works: tourism, tourists and slots. See
/// `game/tourism.rs`.
mod tourism;
/// Trade routes: establishing, pricing, running and cancelling them. See
/// `game/trade_routes.rs`.
mod trade_routes;
/// The turn: beginning a turn, a city's turn and upkeep, modernizing unit
/// queues, and fallout damage. See `game/turn.rs`.
mod turn;
/// What a unique unit fights with beside its numbers. See
/// `game/unit_abilities.rs`.
mod unit_abilities;
/// Units taken in battle instead of killed. See `game/unit_capture.rs`.
mod unit_capture;
/// Unit upgrades: the upgrade graph, prices, host refusals, and upgrading.
/// See `game/unit_upgrades.rs`.
mod unit_upgrades;
/// Units: creating, removing and transferring units, and placing them off a
/// move. See `game/units.rs`.
mod units;
/// Victory: which victories are open, the races, the winner, and how a
/// game ends. See `game/victory.rs`.
mod victory;
/// Visibility: line of sight, unit and player vision, and fog memory. See
/// `game/visibility.rs`.
mod visibility;
pub(crate) use visibility::UnitVisionTable;
/// Vision memo: the stamps and frames that let vision be reused. See
/// `game/vision_memo.rs`.
mod vision_memo;
/// The war log: war records, fronts, participants, losses and moments.
/// See `game/war_log.rs`.
mod war_log;
/// What fighting costs a people, and which cities pay it. See
/// `game/war_weariness.rs`.
mod war_weariness;
/// What Natural Wonders give the units that visit them. See
/// `game/wonder_visits.rs`.
mod wonder_visits;
/// Zones of control for units and escorted formations. See
/// `game/zone_of_control.rs`.
mod zone_of_control;

pub use policy_ledger::{EmpireReading, PolicyLedger, PolicyWorth};
pub use research_quotes::HostResearchQuote;

#[cfg(test)]
mod area_damage_unit_removal_tests;
#[cfg(test)]
mod cityless_civ_tests;

#[cfg(test)]
mod city_transfer_unit_removal_tests;

#[cfg(test)]
mod housing_source_tests;

#[cfg(test)]
mod city_state_unique_tests;

#[cfg(test)]
mod modifier_tests;

#[cfg(test)]
mod age_tests;
#[cfg(test)]
mod speed_scaling_tests;

#[cfg(test)]
mod golden_dedication_tests;

#[cfg(test)]
mod disaster_tests;

#[cfg(test)]
mod fire_tests;

#[cfg(test)]
mod black_swan_tests;

#[cfg(test)]
mod city_trade_tests;

#[cfg(test)]
mod great_person_runtime_tests;
#[cfg(test)]
mod interned_lookup_tests;

#[cfg(test)]
mod mass_driver_tests;

#[cfg(test)]
mod religious_purchase_tests;

#[cfg(test)]
mod score_tests;

#[cfg(test)]
mod city_state_rule_tests;

#[cfg(test)]
mod gold_building_purchase_tests;

#[cfg(test)]
mod corporation_tests;
#[cfg(test)]
mod monopoly_census_tests;

/// A natural wonder is permanent terrain in Civ VI. The generator draws a
/// fixed number of them per map size, and nothing a player does afterwards
/// removes one — so the count a map starts with is the count it ends with.
#[cfg(test)]
mod natural_wonder_permanence_tests;

#[cfg(test)]
mod national_park_tests;

#[cfg(test)]
mod belief_runtime_tests;

#[cfg(test)]
mod one_time_yields_tests;

#[cfg(test)]
mod religion_belief_count_tests;

#[cfg(test)]
mod belief_row_rules_tests;

#[cfg(test)]
mod governor_runtime_tests;

#[cfg(test)]
mod action_family_tests;

#[cfg(test)]
mod arena_only_the_fighting_tests;

#[cfg(test)]
mod envoy_contact_tests;

#[cfg(test)]
mod agenda_cache_tests;

#[cfg(test)]
mod trade_deal_tests;

#[cfg(test)]
mod strategic_resource_tests;

#[cfg(test)]
mod project_runtime_tests;

#[cfg(test)]
mod espionage_runtime_tests;

#[cfg(test)]
mod specialist_tests;

#[cfg(test)]
mod power_tests;

#[cfg(test)]
mod terrestrial_laser_power_tests;

#[cfg(test)]
mod maintenance_tests;

#[cfg(test)]
mod tourism_clamp_tests;

#[cfg(test)]
mod government_runtime_tests;

#[cfg(test)]
mod district_building_wonder_runtime_tests;

pub fn growth_threshold(pop: i32) -> f64 {
    15.0 + 8.0 * (pop - 1) as f64 + ((pop - 1) as f64).powf(1.5).trunc()
}

/// Gathering Storm victory thresholds on standard speed.
/// The seat a live mirror reconstructs. `mirror.rs` addresses it as a bare `0`
/// throughout — `plant_unit(&mut game, 0, …)`, `is_at_war(0, seat)`,
/// `player_unit_ids(0)` — and this names it where the engine has to agree.
pub const MIRRORED_SEAT: usize = 0;

pub const DIPLOMATIC_VICTORY_POINTS: i64 = 20;

/// The New Frontier game modes CIVVIS models. Each is a lobby checkbox that
/// is off in a stock Gathering Storm game and in every tournament lobby.
pub const GAME_MODES: [&str; 3] = ["apocalypse", "secret_societies", "monopolies"];

/// The Exoplanet Expedition's trip on Standard speed, in light-years:
/// `SCIENCE_VICTORY_POINTS_REQUIRED` in Expansion2_GlobalParameters.xml.
/// It is private because it is no game's total on its own: the game speed
/// scales it, and real Online games read 25. Read
/// [`Game::science_victory_points_needed`] instead.
const EXOPLANET_DESTINATION: f64 = 50.0;

/// A world the expedition can be sent to.
///
/// These are the real ones: every temperate planet inside fifty light-years
/// that is actually argued about as a target, at the distance the trip really
/// is, with the thing that is really wrong with it. There is a genuine
/// trade-off in the list and it is the trade-off the field has — the nearest
/// worlds are around flare stars and tidally locked, and the calmest star with
/// a temperate planet is nearly five times further away.
pub struct ExoplanetTarget {
    pub id: &'static str,
    pub name: &'static str,
    /// The trip, in light-years.
    pub light_years: f64,
    /// How habitable it is thought to be. This is what the expedition aims
    /// for, because the distance costs nothing (see [`Game::advance_exoplanet`]).
    pub grade: u8,
}

/// Ordered by distance, nearest first. **Append, never insert** — a saved
/// target is stored by id, but the survey draws from this list by index and
/// re-ordering it re-rolls which worlds a given seed reveals.
pub const EXOPLANET_TARGETS: [ExoplanetTarget; 10] = [
    ExoplanetTarget {
        id: "proxima_b",
        name: "Proxima Centauri b",
        light_years: 4.24,
        grade: 1,
    },
    ExoplanetTarget {
        id: "tau_ceti_e",
        name: "Tau Ceti e",
        light_years: 11.91,
        grade: 1,
    },
    ExoplanetTarget {
        id: "gj273_b",
        name: "Luyten's Star b",
        light_years: 12.35,
        grade: 2,
    },
    ExoplanetTarget {
        id: "teegarden_b",
        name: "Teegarden's Star b",
        light_years: 12.50,
        grade: 2,
    },
    ExoplanetTarget {
        id: "wolf1061_c",
        name: "Wolf 1061 c",
        light_years: 14.05,
        grade: 1,
    },
    ExoplanetTarget {
        id: "hd20794_d",
        name: "82 Eridani d",
        light_years: 19.71,
        grade: 2,
    },
    ExoplanetTarget {
        id: "gj667_cc",
        name: "Gliese 667 Cc",
        light_years: 23.62,
        grade: 2,
    },
    ExoplanetTarget {
        id: "gliese12_b",
        name: "Gliese 12 b",
        light_years: 39.70,
        grade: 1,
    },
    ExoplanetTarget {
        id: "trappist1_e",
        name: "TRAPPIST-1 e",
        light_years: 40.66,
        grade: 2,
    },
    ExoplanetTarget {
        id: "lhs1140_b",
        name: "LHS 1140 b",
        light_years: 48.93,
        grade: 3,
    },
];

/// Where the expedition goes if nothing has been surveyed at all: the world
/// anybody would already have heard of, at the far end of the list and very
/// nearly the fifty light-years this engine has always quoted.
pub const EXOPLANET_DEFAULT_TARGET: &str = "lhs1140_b";

/// How many of the roster a civilization has found, per thing it has put above
/// the air. Detection is not a matter of distance — TRAPPIST-1 is forty
/// light-years out and was found early because its star is small enough for a
/// planet to blot out a real fraction of it, while plenty of nearer worlds are
/// still argued over — so what a survey buys is *more of the list*, not the
/// near end of it.
///
/// This is the payoff the Moon landing and the Mars colony did not have. Both
/// were dead ends: the Moon paid a one-off Culture bonus and Mars paid nothing
/// at all, so a civilization racing the science victory correctly skipped
/// straight past both. Now they are the survey, and what they buy is which
/// world humanity actually reaches.
pub const EXOPLANET_SURVEY: [(&str, usize); 3] = [
    ("launch_earth_satellite", 3),
    ("launch_moon_landing", 2),
    ("launch_mars_colony", 2),
];

/// Every civilization's standing in every victory race, each as a percentage of
/// what that race requires. Produced by [`Game::victory_races`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VictoryRaces {
    pub science: f64,
    pub science_projects: usize,
    pub science_project_target: usize,
    /// Current progress of an active Exoplanet Expedition. On a mirrored
    /// Civilization VI board this is the host's Science Victory Points, which
    /// are the real distance shown by World Rankings rather than a simulation.
    pub exoplanet_distance: f64,
    /// Science Victory Points required on this game's speed: the host's own
    /// total on a mirrored board, otherwise fifty light-years scaled by the
    /// speed ([`Game::exoplanet_destination`]).
    pub exoplanet_distance_target: f64,
    /// The host-reported Science Victory Points gained per turn when available,
    /// including the current effects of Lagrange and Terrestrial Laser Stations.
    pub exoplanet_speed: f64,
    pub techs: usize,
    pub tech_total: usize,
    pub culture: f64,
    pub foreign_tourists: i64,
    pub culture_target: i64,
    pub civics: usize,
    pub civic_total: usize,
    pub domestic_tourists: i64,
    pub rival_domestic: i64,
    pub leading_domestic: i64,
    pub religious: f64,
    pub converted_civs: usize,
    pub religious_target: usize,
    /// Cities anywhere following this seat's religion, the religion lane's
    /// own number on the shipped overview ([`Game::cities_following_religion`]).
    pub cities_following_religion: usize,
    pub diplomatic: f64,
    pub diplomatic_points: i64,
    pub domination: f64,
    pub controlled_capitals: usize,
    pub capital_target: usize,
    pub score: f64,
    pub score_points: i64,
}
pub const TOURISM_PER_VISITOR: f64 = 200.0;

/// Faith for a pantheon at STANDARD speed. Read it through
/// `Game::pantheon_faith_cost`, never directly: the number that matters is this one
/// scaled by the game's speed, and using the constant raw is the defect that hid
/// here for the whole project.
pub const PANTHEON_FAITH_STANDARD: f64 = 25.0;

/// The pantheons that pay a Holy Site for the ground around it, and the plot
/// each one is paid for.
///
/// Every row is the same shipped modifier — `DISTRICT_HOLY_SITE`,
/// `YIELD_FAITH`, `Amount 1`, subject `CITY_FOLLOWS_PANTHEON_REQUIREMENTS` —
/// differing only in its `TerrainType`/`FeatureType`, which is why the engine
/// carries one predicate and three rows rather than three branches. The plot
/// name is matched against a terrain OR a feature so both shipped modifier
/// types (`MODIFIER_ALL_CITIES_TERRAIN_ADJACENCY` and
/// `MODIFIER_ALL_CITIES_FEATURE_ADJACENCY`) read the same way.
const PANTHEON_HOLY_SITE_ADJACENCY: [(&str, &str); 3] = [
    // DESERT_FOLKLORE_FAITHDESERT{,HILLS}ADJACENCY
    ("holy_site_desert_faith", "desert"),
    // DANCE_OF_THE_AURORA_FAITHTUNDRA{,HILLS}ADJACENCY
    ("holy_site_tundra_faith", "tundra"),
    // SACRED_PATH_FAITHFEATUREADJACENCY, FEATURE_JUNGLE
    ("holy_site_jungle_faith", "jungle"),
];

/// How far from a Holy Site a kill still pays God of War.
/// `PLOT_EIGHT_INCLUDE_HOLY_SITE`: `REQUIREMENT_PLOT_ADJACENT_DISTRICT_TYPE_MATCHES`
/// with `MinRange 0` and `MaxRange 8`, and the shipped text says the same —
/// "within 8 tiles of a Holy Site district". The requirement names no owner,
/// so any Holy Site on the map answers it.
const GOD_OF_WAR_HOLY_SITE_RANGE: i32 = 8;

const STANDARD_DEAL_TURNS: u32 = 30;
/// `DiplomaticActions.Cost` of `DIPLOACTION_DIPLOMATIC_DELEGATION` and
/// `_RESIDENT_EMBASSY`, at Standard speed ([`Game::diplomatic_mission_gold`]).
const DELEGATION_GOLD: f64 = 25.0;
const EMBASSY_GOLD: f64 = 50.0;
/// Civ VI's published grievance caps and one-off values. City occupation and
/// razing begin from a population-scaled share of the capture cap; the
/// casus-belli profile below applies the published proportional modifiers.
const FORMAL_WAR_GRIEVANCES: f64 = 100.0;
const CITY_CAPTURE_GRIEVANCES: f64 = 50.0;
const CITY_RAZE_GRIEVANCES: f64 = 150.0;
const CITY_STATE_SUZERAIN_WAR_GRIEVANCES: f64 = 100.0;
const CITY_STATE_ENVOY_WAR_GRIEVANCES: f64 = 50.0;
const CITY_STATE_CONQUEST_GRIEVANCES: f64 = 50.0;
/// Turns from one Special Session to the next, at every speed.
/// `WORLD_CONGRESS_MIN_TIME_BETWEEN_SPECIAL_SESSIONS` is 15 and has no row in
/// `GameSpeed_Durations`. It runs from the results, the turn after the session,
/// and the next request takes a turn to convene: 956 pairs of sessions in 1,500
/// live Online games are exactly 17 turns apart, and none are closer.
const SPECIAL_SESSION_SPACING: u32 = 15 + 2;

/// `FAVOR_COST_FOR_EMERGENCY`: what each request costs the one who calls it.
pub const SPECIAL_SESSION_FAVOR: f64 = 30.0;
/// Measured: 8 of 8 razed in live games cost exactly this with every major
/// that had met the city-state.
const CITY_STATE_RAZE_GRIEVANCES: f64 = 140.0;
/// `WARMONGER_FINAL_MAJOR_CITY_MULTIPLIER`: a kept last city counts double.
const LAST_CITY_MULTIPLIER: f64 = 200.0 / 100.0;
/// `WARMONGER_REDUCTION_IF_AT_WAR`: what is left of the last city's charge for
/// a leader itself at war with the fallen one.
const LAST_CITY_LEFT_AT_WAR: f64 = 1.0 - 40.0 / 100.0;
/// `WARMONGER_REDUCTION_IF_DENOUNCED`: and for one that had denounced it.
const LAST_CITY_LEFT_DENOUNCED: f64 = 1.0 - 20.0 / 100.0;
/// `DiplomaticActions_XP2`, the same in its four rows: what asking for a
/// promise costs in Favor, paid back when it is refused, and the Grievances of
/// a refusal (`GrievancesForRefusal`) and of each thing done after one
/// (`GrievancesPerIncursion`).
pub(crate) const PROMISE_REQUEST_FAVOR: f64 = 30.0;
const PROMISE_REFUSED_GRIEVANCES: f64 = 25.0;
const PROMISE_REFUSED_AND_CONTINUED_GRIEVANCES: f64 = 25.0;
/// "The promise made to you ... has been broken (100 Grievances generated)":
/// the two above at `GRIEVANCE_MULTIPLIER_FOR_BROKEN_PROMISE` 200.
const PROMISE_BROKEN_GRIEVANCES: f64 = 100.0;
/// A promise and a refusal both stand this long at every speed: 480 of 505
/// refusals in 361 live Online games lapsed after 30 or 31 turns, and all but
/// one of the rest had been renewed.
const PROMISE_TURNS: u32 = 30;
/// `CITY_MIN_DISTANCE_FOR_INCURSION`: how near a new city has to stand to one
/// of theirs for a leader to ask that it be the last.
const SETTLING_INCURSION_DISTANCE: i32 = 8;
/// Gathering Storm's `WORLD_CONGRESS_REQUEST_FOR_MILITARY_AID_GRIEVANCES_MIN`.
const MILITARY_AID_REQUEST_GRIEVANCES_MIN: f64 = 200.0;

/// The grievance share a third party acquires from its relationship with the
/// directly aggrieved civilization.  These are intentionally applied once at
/// the event boundary rather than recursively through `add_grievances`.
const ALLIED_GRIEVANCE_SHARE: f64 = 0.50;
const FRIEND_GRIEVANCE_SHARE: f64 = 0.25;

/// One named declaration framework.  Values are expressed against the
/// ordinary Formal War declaration, capture, and raze bases above.  Razing
/// starts at three times the capture base, so the published 600% Liberation
/// penalty is a 2.0 multiplier here rather than a misleading 6.0.
#[derive(Clone, Copy, Debug, PartialEq)]
struct CasusBelliProfile {
    id: &'static str,
    declaration_multiplier: f64,
    capture_multiplier: f64,
    raze_multiplier: f64,
}

impl CasusBelliProfile {
    fn declaration_grievances(self) -> f64 {
        FORMAL_WAR_GRIEVANCES * self.declaration_multiplier
    }
}

/// Every declaration form uses one source of truth for both admission and
/// city-fate accounting.  Aliases keep older saved action logs readable while
/// new observations always emit the explicit `_war` IDs.
/// Native unilateral declaration name, shared by permission checks and orders.
/// Joint wars need a partner/deal and are not unilateral native sessions.
pub fn native_war_statement(casus_belli: &str) -> Option<&'static str> {
    Some(match casus_belli_profile(casus_belli)?.id {
        "surprise_war" => "DECLARE_SURPRISE_WAR",
        "formal_war" => "DECLARE_FORMAL_WAR",
        "holy_war" => "DECLARE_HOLY_WAR",
        "liberation_war" => "DECLARE_LIBERATION_WAR",
        "reconquest_war" => "DECLARE_RECONQUEST_WAR",
        "protectorate_war" => "DECLARE_PROTECTORATE_WAR",
        "colonial_war" => "DECLARE_COLONIAL_WAR",
        "territorial_war" => "DECLARE_TERRITORIAL_WAR",
        "golden_age_war" => "DECLARE_GOLDEN_AGE_WAR",
        "retribution_war" => "DECLARE_WAR_OF_RETRIBUTION",
        "ideological_war" => "DECLARE_IDEOLOGICAL_WAR",
        _ => return None,
    })
}

fn casus_belli_profile(id: &str) -> Option<CasusBelliProfile> {
    let profile = match id {
        "surprise_war" | "surprise" => CasusBelliProfile {
            id: "surprise_war",
            declaration_multiplier: 1.5,
            capture_multiplier: 1.5,
            raze_multiplier: 1.5,
        },
        "formal_war" | "formal" => CasusBelliProfile {
            id: "formal_war",
            declaration_multiplier: 1.0,
            capture_multiplier: 1.0,
            raze_multiplier: 1.0,
        },
        "holy_war" | "holy" => CasusBelliProfile {
            id: "holy_war",
            declaration_multiplier: 0.5,
            capture_multiplier: 0.5,
            // `RazeWarmongerPercent` 50 against the Formal War's 300.
            raze_multiplier: 1.0 / 6.0,
        },
        "joint_war" | "joint" => CasusBelliProfile {
            id: "joint_war",
            declaration_multiplier: 1.0,
            capture_multiplier: 1.0,
            raze_multiplier: 1.0,
        },
        "reconquest_war" | "reconquest" => CasusBelliProfile {
            id: "reconquest_war",
            declaration_multiplier: 0.0,
            // `CaptureWarmongerPercent` and `RazeWarmongerPercent` are 0 too.
            capture_multiplier: 0.0,
            raze_multiplier: 0.0,
        },
        "protectorate_war" | "protectorate" => CasusBelliProfile {
            id: "protectorate_war",
            declaration_multiplier: 0.0,
            capture_multiplier: 1.0,
            raze_multiplier: 1.0,
        },
        "liberation_war" | "liberation" => CasusBelliProfile {
            id: "liberation_war",
            declaration_multiplier: 0.0,
            capture_multiplier: 1.0,
            raze_multiplier: 2.0,
        },
        "colonial_war" | "colonial" => CasusBelliProfile {
            id: "colonial_war",
            declaration_multiplier: 0.5,
            capture_multiplier: 0.5,
            raze_multiplier: 1.0,
        },
        "territorial_war" | "territorial" => CasusBelliProfile {
            id: "territorial_war",
            declaration_multiplier: 0.75,
            capture_multiplier: 0.75,
            raze_multiplier: 0.5,
        },
        "golden_age_war" | "golden_age" => CasusBelliProfile {
            id: "golden_age_war",
            declaration_multiplier: 0.25,
            capture_multiplier: 0.25,
            raze_multiplier: 1.0,
        },
        "retribution_war" | "retribution" => CasusBelliProfile {
            id: "retribution_war",
            declaration_multiplier: 0.5,
            capture_multiplier: 0.5,
            raze_multiplier: 2.0 / 3.0,
        },
        "ideological_war" | "ideological" => CasusBelliProfile {
            id: "ideological_war",
            declaration_multiplier: 0.5,
            capture_multiplier: 0.5,
            raze_multiplier: 0.5,
        },
        _ => return None,
    };
    Some(profile)
}
/// Shipped `GOVERNMENT_BASE_ANARCHY_TURNS`: returning to a government the
/// civilization has already run costs this many turns of Anarchy.
pub const GOVERNMENT_BASE_ANARCHY_TURNS: u32 = 2;
/// Shipped `DIPLOMACY_PEACE_MIN_TURNS`: a peace treaty holds for ten turns on
/// standard speed before either signatory may declare war again.
const PEACE_TREATY_TURNS: u32 = 10;

/// Extra damage a defender takes when a `force_retreat` attacker beats it and
/// it has nowhere to withdraw to. Civilization VI's Winged Hussar deals its
/// retreat damage in place of the move; cornering the loser is the punishment,
/// not a reprieve.
const FORCED_RETREAT_BLOCKED_DAMAGE: i32 = 10;
/// Shipped `Eras_XP1.GameEraMinimumTurns`: every era is held open this many
/// standard turns before the next one may begin, whatever the field has
/// researched. It is the same 40 for every era in the table.
const ERA_MINIMUM_TURNS: u32 = 40;
/// Shipped `Eras_XP1.GameEraMaximumTurns`: every standard-speed world era
/// closes by its sixtieth turn.
const ERA_MAXIMUM_TURNS: u32 = 60;
/// Shipped `NEXT_ERA_TURN_COUNTDOWN` warning after the field median advances.
const NEXT_ERA_COUNTDOWN_TURNS: u32 = 10;
/// Shipped `TECH_COST_PERCENT_CHANGE_BEFORE_GAME_ERA` and
/// `CIVIC_COST_PERCENT_CHANGE_BEFORE_GAME_ERA` (both -20 in
/// `Expansion2_GlobalParameters.xml`): a node from an era before the world era.
const ERA_COST_PERCENT_BEFORE_WORLD_ERA: f64 = -20.0;
/// Shipped `TECH_COST_PERCENT_CHANGE_AFTER_GAME_ERA` and
/// `CIVIC_COST_PERCENT_CHANGE_AFTER_GAME_ERA` (both +20): a node from a later era.
const ERA_COST_PERCENT_AFTER_WORLD_ERA: f64 = 20.0;
/// Shipped `DIPLOMACY_WAR_MIN_TURNS`: a war runs ten turns before either side
/// may sue for peace. Declaring is a commitment, not a gesture.
const WAR_MIN_TURNS: u32 = 10;
/// Shipped `BARBARIAN_CAMP_MINIMUM_DISTANCE_CITY`: no camp is seated within
/// four tiles of a city, anybody's.
const BARBARIAN_CAMP_MINIMUM_DISTANCE_CITY: i32 = 4;
/// Shipped `BARBARIAN_CAMP_MINIMUM_DISTANCE_ANOTHER_CAMP`: camps stand seven
/// tiles apart, so a region that already has one is done.
const BARBARIAN_CAMP_MINIMUM_DISTANCE_ANOTHER_CAMP: i32 = 7;
/// Shipped `BARBARIAN_CAMP_COASTAL_SPAWN_ROLL`: one in six eligible coastal
/// camps is a naval outpost. The classification persists for the camp's life.
const BARBARIAN_CAMP_COASTAL_SPAWN_ROLL: usize = 6;
/// A camp without a Scout raises one, one turn in this many. Fitted to the
/// Scouts the live seat meets, not shipped data.
const BARBARIAN_SCOUT_REPLACEMENT_ODDS: usize = 5;

/// Combat Strength a unit loses to its wounds: a tenth of a point for each hit
/// point lost. The host's preview prints the whole number (0 at 95, 1 at 94 and
/// at 85, 2 at 84) and strikes with the fraction: over 2,120 live previews the
/// damage it names is this formula's to the point in 93%, and in 83% with the
/// printed number (`docs/FIDELITY.md`, "The host's blow").
#[inline]
pub fn wounded_penalty(hp: i32) -> f64 {
    f64::from(100 - hp.clamp(0, 100)) / 10.0
}

pub fn effective_strength(base: f64, hp: i32) -> f64 {
    (base - wounded_penalty(hp)).max(0.0)
}

/// What the host rolls for a blow between equals: a whole number, each of
/// [`BLOW_FACES`] equally likely from [`BLOW_LOW`] up, so 24 to 35 and never 36
/// (shipped `COMBAT_BASE_DAMAGE` 24, `COMBAT_MAX_EXTRA_DAMAGE` 12). Of 1,154
/// live blows brought to even strengths each face came up 77 to 106 times and
/// 36 five times.
pub const BLOW_LOW: f64 = 24.0;
pub const BLOW_FACES: u32 = 12;
/// The highest face, and the mean of them all.
pub const BLOW_HIGH: f64 = 35.0;
pub const BLOW_MEAN: f64 = 29.5;
/// The lowest and the highest blow as shares of the mean one.
pub const BLOW_LOW_SHARE: f64 = BLOW_LOW / BLOW_MEAN;
pub const BLOW_HIGH_SHARE: f64 = BLOW_HIGH / BLOW_MEAN;
/// The natural logarithm of 1.04: a point of strength is 4% more damage,
/// compounding (shipped `COMBAT_POWER_SCALING` 0.04).
const LN_BLOW_STEP: f64 = 0.039_220_713_153_281_33;

/// How much harder than an even blow one lands at these strengths.
#[inline]
pub fn blow_scale(att: f64, def: f64) -> f64 {
    ((att - def) * LN_BLOW_STEP).exp()
}

/// The mean blow, before any rounding or clamp.
#[inline]
pub fn blow_centre(att: f64, def: f64) -> f64 {
    BLOW_MEAN * blow_scale(att, def)
}

/// One roll of the blow's die, or its mean on a board that only plans
/// ([`Rng::with_mean_blows`]).
#[inline]
fn blow_roll(rng: &mut Rng) -> f64 {
    let face = BLOW_LOW
        + rng
            .uniform(0.0, f64::from(BLOW_FACES))
            .floor()
            .min(BLOW_HIGH - BLOW_LOW);
    if rng.mean_blows() {
        BLOW_MEAN
    } else {
        face
    }
}

pub fn damage(att: f64, def: f64, rng: &mut Rng) -> i32 {
    let d = blow_scale(att, def) * blow_roll(rng);
    (d.round() as i32).clamp(1, 100)
}

/// The damage each side of a melee exchange really takes, `(to the defender,
/// to the attacker)`: one that would kill both kills one. The side carried
/// further past its last hit point dies and the other stands on 1. All 12 live
/// previews of such an exchange say so, and after a live melee kill the other
/// side stood on exactly 1 in 24 fights and on 2, 3 or 5 in 9. No tie has been
/// seen; one goes to the defender here.
pub fn settle_melee(dealt: i32, defender_hp: i32, taken: i32, attacker_hp: i32) -> (i32, i32) {
    let (past_defender, past_attacker) = (dealt - defender_hp, taken - attacker_hp);
    if past_defender < 0 || past_attacker < 0 {
        (dealt, taken)
    } else if past_defender > past_attacker {
        (dealt, attacker_hp - 1)
    } else {
        (defender_hp - 1, taken)
    }
}

/// The most one blow takes from a city: its whole health. A unit has 100
/// hit points and a blow on one stops there ([`damage`]); a city centre has
/// 200, and the live host lets a blow on one run to 200. In 178 live
/// 6-player Deity games (2026-12-08..15) 25 of 385 blows on a city of ours
/// without walls took more than 100 (a Knight 200 to 25 at t68, a Llanero 200
/// to 30, a Tank 159 to 33), every one on a health that chained exactly from
/// the blow before it, and the largest blows on health and on walls alike
/// stopped at exactly 200 (a Jet Bomber's walls 300 to 100).
pub const CITY_BLOW_CAP: i32 = 200;

/// The share of a player's Gold the live host folds into its military
/// strength. Each rival row carries the host's figure with and without the
/// treasury (`GetMilitaryStrength`, `GetMilitaryStrengthWithoutTreasury`);
/// across 28,898 rival rows of live 6-player Deity games (2026-12-08..15) the
/// difference over the rival's Gold has a median 0.0835 (0.08 before turn
/// 100, 0.10 after turn 125), and 0.0835 x Gold misses it by a median 4.4.
pub const MILITARY_TREASURY_SHARE: f64 = 0.0835;

/// [`damage`] for a blow on a city: the same roll and the same draw, capped
/// at [`CITY_BLOW_CAP`] instead of a unit's 100.
pub fn damage_to_city(att: f64, def: f64, rng: &mut Rng) -> i32 {
    let d = blow_scale(att, def) * blow_roll(rng);
    (d.round() as i32).clamp(1, CITY_BLOW_CAP)
}

/// [`damage`] with its roll taken at its mean: the blow a
/// controller should expect without consuming the game RNG or rounding to a
/// particular roll. Stated here, beside the roll it is the centre of, so the
/// two cannot drift.
pub fn expected_damage(att: f64, def: f64) -> f64 {
    blow_centre(att, def).clamp(1.0, 100.0)
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct GreatWorkPiece {
    pub kind: String,
    /// The era the work was created in (for artifacts, the era dug up).
    pub era: usize,
    /// The creating Great Person, or a source tag for relics and artifacts.
    pub creator: String,
    /// What a work of art is: a sculpture, portrait, landscape or religious
    /// piece. An Art Museum is themed by three of one type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<Name>,
    /// Whether the host keeps this work in an Art Museum. `None` where the
    /// model decides which slot it takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_art_museum: Option<bool>,
    /// Works by a few people carry twice the Tourism of their kind.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub doubles_tourism: bool,
}

/// The Great Person a kill by this unit feeds under Wolin, by the class lists
/// of `ABILITY_WOLIN_LAND_UNITS` and `ABILITY_WOLIN_NAVAL_UNITS`.
///
/// The killer decides; the victim's domain does not enter into it, so a
/// Crossbowman that sinks a Galley earns General points. Air units, carriers
/// and the Giant Death Robot (`CLASS_GIANT_DEATH_ROBOT` alone) are on neither
/// list, and CIVVIS files the Robot under `melee`, so it is named here.
fn wolin_great_person_class(kind: &str, spec: &crate::rules::UnitSpec) -> Option<&'static str> {
    if kind == "giant_death_robot" {
        return None;
    }
    match spec.promotion_class.as_str() {
        "melee" | "ranged" | "anti_cavalry" | "heavy_cavalry" | "light_cavalry" | "recon"
        | "siege" | "warrior_monk" | "nihang" => Some("general"),
        "naval_melee" | "naval_raider" | "naval_ranged" => Some("admiral"),
        _ => None,
    }
}

fn pair(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

fn cube_round(q: f64, r: f64, s: f64) -> Pos {
    let mut rq = q.round();
    let mut rr = r.round();
    let rs = s.round();
    let q_delta = (rq - q).abs();
    let r_delta = (rr - r).abs();
    let s_delta = (rs - s).abs();
    if q_delta > r_delta && q_delta > s_delta {
        rq = -rr - rs;
    } else if r_delta > s_delta {
        rr = -rq - rs;
    }
    (rq as i32, rr as i32)
}

/// EXPERIMENT ONLY (one game per process): rival cities the tested seat has not seen.
pub(crate) static HIDDEN_RIVAL_CITIES: std::sync::Mutex<Vec<(usize, Pos)>> =
    std::sync::Mutex::new(Vec::new());

/// EXPERIMENT ONLY, never merged: free advantages for the measured seat
/// (`handicap_exempt`), read once from `CIVVIS_SEAT_GIFT`: a comma list such as
/// `production@60-120=15,amenities=1` (yields in percent, `@from-to` in turns).
#[derive(Default)]
pub(crate) struct SeatGift {
    pub yields: Vec<(u32, u32, Yields)>,
    /// Beliefs our own founding and evangelizing ask for first, in order.
    pub beliefs: Vec<String>,
    pub strength: f64,
    pub era_score: i64,
    pub housing: f64,
    pub amenities: i64,
    pub trade: i64,
    pub settlers: usize,
    pub builders: usize,
    pub space: f64,
    /// Factors on what the seat's own AI thinks a yield is worth, and on its
    /// citizens' weights, by turn window.
    pub price: Vec<(u32, u32, Yields)>,
    pub citizen: Vec<(u32, u32, Yields)>,
    pub no_god_king: bool,
    pub growth_envoys: bool,
    /// Religion: turns at which ships and sight of every rival come free,
    /// extra moves and theological strength for religious units, and a factor
    /// on the Pressure one spread adds.
    pub ships: u32,
    pub sight: u32,
    pub sight_land: u32,
    pub sight_sea: u32,
    pub holy_moves: f64,
    pub theology: f64,
    pub spread: f64,
    /// Percent on the seat's Great Person points and on its Tourism.
    pub great_people: f64,
    pub tourism: f64,
    /// Diplomatic Favor a turn.
    pub favor: f64,
    /// Pingala holds the first titles: 1 Researcher first, 2 Connoisseur first.
    pub pingala: f64,
    /// A Religion seat no rival follows turns to Culture (1) or Science (2)
    /// inside this window of turns.
    pub leave: Option<(u32, u32, f64)>,
    /// A Religion or Culture seat claims its Government Plaza too.
    pub plaza: f64,
}

/// The product of every window of `list` that holds `turn`.
pub(crate) fn gift_factors(list: &[(u32, u32, Yields)], turn: u32) -> Option<Yields> {
    let mut out: Option<Yields> = None;
    for (_, _, y) in list
        .iter()
        .filter(|(from, to, _)| (*from..*to).contains(&turn))
    {
        let o = out.get_or_insert(Yields {
            food: 1.0,
            production: 1.0,
            gold: 1.0,
            science: 1.0,
            culture: 1.0,
            faith: 1.0,
        });
        o.food *= y.food;
        o.production *= y.production;
        o.gold *= y.gold;
        o.science *= y.science;
        o.culture *= y.culture;
        o.faith *= y.faith;
    }
    out
}

pub(crate) fn seat_gift() -> Option<&'static SeatGift> {
    static GIFT: std::sync::OnceLock<Option<SeatGift>> = std::sync::OnceLock::new();
    GIFT.get_or_init(|| {
        let text = std::env::var("CIVVIS_SEAT_GIFT").ok()?;
        let mut gift = SeatGift::default();
        for part in text.split(',').filter(|part| !part.is_empty()) {
            let (key, value) = part.split_once('=').expect("gift needs a value");
            let value: f64 = value.parse().expect("gift needs a number");
            let (key, window) = key.split_once('@').unwrap_or((key, "0-999"));
            let (from, to) = window.split_once('-').expect("window is from-to");
            let (from, to) = (from.parse().expect("turn"), to.parse().expect("turn"));
            let mut yields = Yields::default();
            if let Some((list, name)) = key
                .strip_prefix("price_")
                .map(|name| (0, name))
                .or_else(|| key.strip_prefix("citizen_").map(|name| (1, name)))
            {
                let mut factor = Yields {
                    food: 1.0,
                    production: 1.0,
                    gold: 1.0,
                    science: 1.0,
                    culture: 1.0,
                    faith: 1.0,
                };
                match name {
                    "science" => factor.science = value,
                    "production" => factor.production = value,
                    "food" => factor.food = value,
                    "culture" => factor.culture = value,
                    "gold" => factor.gold = value,
                    "faith" => factor.faith = value,
                    _ => panic!("unknown price {name}"),
                }
                if list == 0 {
                    gift.price.push((from, to, factor));
                } else {
                    gift.citizen.push((from, to, factor));
                }
                continue;
            }
            if let Some(belief) = key.strip_prefix("belief_") {
                gift.beliefs.push(belief.to_string());
                continue;
            }
            match key {
                "noking" => gift.no_god_king = value > 0.0,
                "ships" => gift.ships = value as u32,
                "sight" => gift.sight = value as u32,
                "sightland" => gift.sight_land = value as u32,
                "sightsea" => gift.sight_sea = value as u32,
                // Read by `contact_ship_trial_goal` itself.
                "shipgoal" | "shiproute" | "spreadroute" => {}
                "holymoves" => gift.holy_moves = value,
                "theology" => gift.theology = value,
                "spread" => gift.spread = value,
                "greatpeople" => gift.great_people = value,
                "favor" => gift.favor = value,
                "pingala" => gift.pingala = value,
                "leave" => gift.leave = Some((from, to, value)),
                "plaza" => gift.plaza = value,
                "tourism" => gift.tourism = value,
                "envoys" => gift.growth_envoys = value > 0.0,
                "housing" => gift.housing = value,
                "amenities" => gift.amenities = value as i64,
                "trade" => gift.trade = value as i64,
                "settlers" => gift.settlers = value as usize,
                "builders" => gift.builders = value as usize,
                "space" => gift.space = value,
                "strength" => gift.strength = value,
                "era" => gift.era_score = value as i64,
                "science" => yields.science = value,
                "production" => yields.production = value,
                "food" => yields.food = value,
                "culture" => yields.culture = value,
                "gold" => yields.gold = value,
                "faith" => yields.faith = value,
                _ => panic!("unknown gift {key}"),
            }
            gift.yields.push((from, to, yields));
        }
        Some(gift)
    })
    .as_ref()
}

impl Game {
    /// Stock setup profile governing this world. Exact stock dimensions win;
    /// custom maps fall back to the profile for their major-player count.
    pub fn map_size(&self) -> &'static MapSize {
        MapSize::from_dimensions(self.map.width, self.map.height).unwrap_or_else(|| {
            let majors = self
                .players
                .iter()
                .filter(|player| !player.is_minor && !player.is_barbarian)
                .count();
            MapSize::for_players(majors)
        })
    }

    pub fn max_religions(&self) -> usize {
        self.map_size().max_religions
    }

    /// Whether the lobby switched on one of the New Frontier game modes.
    /// Nothing outside a mode's own rules may consult this: a mode is a
    /// pre-game setting, not a mid-game state.
    pub fn game_mode(&self, mode: &str) -> bool {
        self.game_modes.contains(mode)
    }

    /// Replace native observations without modifying the shared constructor
    /// rules or retaining knowledge from a newer export after a rewind.
    pub(crate) fn set_host_research_prerequisites(
        &mut self,
        observations: BTreeMap<Name, Vec<Name>>,
    ) -> Result<(), String> {
        if let Some(base) = self.host_research_base_rules.take() {
            self.rules = base;
        }
        self.host_revealed_research = Arc::new(BTreeSet::new());
        self.host_research_eligibility = Arc::new(BTreeMap::new());
        let revealed: BTreeSet<_> = observations.keys().copied().collect();
        let mut changes = BTreeMap::new();
        for (node, mut parents) in observations {
            let Some(spec) = self.rules.techs.get(&node) else {
                return Err(format!("unknown node {node}"));
            };
            if parents
                .iter()
                .any(|parent| !self.rules.techs.contains_key(parent))
            {
                return Err(format!("unknown prerequisite for {node}"));
            }
            parents.sort();
            parents.dedup();
            let mut generated = spec.requires.clone();
            generated.sort();
            generated.dedup();
            if parents != generated {
                changes.insert(node, parents);
            }
        }
        if changes.is_empty() {
            self.host_revealed_research = Arc::new(revealed);
            return Ok(());
        }
        let base = self.rules.clone();
        let mut observed = (*base).clone();
        for (node, parents) in changes {
            observed.techs.get_mut(&node).unwrap().requires = parents;
        }
        // AdvancedAi routes research through this compiled transitive index,
        // not the direct lists alone. Keep every descendant's index coherent.
        observed.index_tech_ancestors();
        // The ancestry walk follows each node at most once, including in a
        // cycle. A node in its own ancestry is exactly a cycle member.
        let cyclic = |rules: &Rules| {
            rules
                .tech_ancestors
                .iter()
                .any(|(node, ancestors)| ancestors.contains(node.as_str()))
        };
        if cyclic(&observed) {
            // A revealed technology can name a still hidden parent. The
            // simulator may have drawn the opposite order for those two
            // random nodes. Discard only a guessed edge that closes a loop
            // back through a revealed node. Never drop a host or fixed edge.
            for (node, spec) in observed.techs.iter_mut() {
                if !spec.random_prereqs || revealed.contains(node) {
                    continue;
                }
                spec.requires.retain(|parent| {
                    !(revealed.contains(parent)
                        && base.techs[parent].random_prereqs
                        && observed.tech_ancestors[parent].contains(node.as_str()))
                });
            }
            observed.index_tech_ancestors();
            if cyclic(&observed) {
                return Err("cyclic prerequisites".into());
            }
        }
        self.host_research_base_rules = Some(base);
        self.host_revealed_research = Arc::new(revealed);
        self.rules = Arc::new(observed);
        Ok(())
    }

    fn host_research_prerequisites(&self) -> BTreeMap<Name, Vec<Name>> {
        let Some(base) = &self.host_research_base_rules else {
            return BTreeMap::new();
        };
        self.rules
            .techs
            .iter()
            // Keep the distinction between a revealed random branch and a
            // guessed one when rebuilding the overlay after loading a save.
            // A repair to a hidden node is never an observation.
            .filter(|(node, spec)| {
                self.host_revealed_research.contains(*node)
                    && (spec.random_prereqs || spec.requires != base.techs[*node].requires)
            })
            .map(|(node, spec)| (*node, spec.requires.clone()))
            .collect()
    }
    pub fn tech_cost(&self, technology: &str) -> f64 {
        let spec = &self.rules.techs[technology];
        self.tree_cost(spec.cost, spec.era)
    }

    pub fn civic_cost(&self, civic: &str) -> f64 {
        let spec = &self.rules.civics[civic];
        self.tree_cost(spec.cost, spec.era)
    }

    /// Gathering Storm prices a technology or civic from an era before the
    /// world era at 80% and one from a later era at 120%, whatever the
    /// distance: `Expansion2_GlobalParameters.xml` sets
    /// `TECH_COST_PERCENT_CHANGE_BEFORE_GAME_ERA` -20 and `..._AFTER_GAME_ERA`
    /// +20 (lines 244/246), and the same `CIVIC_` pair (48/50).
    ///
    /// Round down once, after both multipliers. In 83 stock Deity games
    /// (T11, Online, Diplomatic victory off), that matches all 1,621,223
    /// non-Future research quotes. Rounding before the era adjustment misses
    /// 97,333 of them, and leaving a fractional price misses 17,090.
    /// Future technologies were quoted at 1320 and 1380 before the Future world
    /// era and at 1100 and 1150 in it. Civics, which the frames quote only
    /// through progress: of 1,461 unboosted completions from an era behind the
    /// world, 86% fall inside the live bound at 80% against 10% at the base cost.
    fn tree_cost(&self, cost: f64, era: usize) -> f64 {
        let percent = match era.cmp(&self.world_era) {
            std::cmp::Ordering::Less => ERA_COST_PERCENT_BEFORE_WORLD_ERA,
            std::cmp::Ordering::Equal => 0.0,
            std::cmp::Ordering::Greater => ERA_COST_PERCENT_AFTER_WORLD_ERA,
        };
        (cost * f64::from(self.game_speed.cost_percent()) * (100.0 + percent) / 10_000.0).floor()
    }

    pub fn growth_cost(&self, population: i32) -> f64 {
        // GetGrowthThreshold returns a whole Food cost. The Food bank
        // itself is fractional, including the overflow after growth.
        self.game_speed.scale(growth_threshold(population)).floor()
    }

    /// Faith needed to found a pantheon, scaled by game speed like every other cost.
    ///
    /// ⚠⚠⚠ THIS WAS A BARE `25.0` IN TWO PLACES, AND IT COST CIVVIS THE DECISION
    /// ENTIRELY IN LIVE GAMES. Every neighbouring cost above already scales — techs,
    /// civics, growth — and this one did not, so on any speed but Standard CIVVIS
    /// was asking for a different game's price.
    ///
    /// Measured on live run `civvis-20260803T191900Z` (Online speed, Rome/Trajan):
    /// Civilization VI raised `ENDTURN_BLOCKING_PANTHEON` on **turn 19 at faith 11**,
    /// and faith went 11 -> 0 when the pantheon was taken. CIVVIS's gate wanted 25,
    /// so `ChoosePantheon` was never a legal action, `civvis_orders` emitted nothing
    /// for turns 18/19/20 on replay, and the mod's fallback answered instead — by
    /// walking `GameInfo.Beliefs()` and taking the FIRST UNTAKEN ROW. The empire's
    /// one permanent pantheon was chosen by database order, in every live game.
    ///
    /// The host charges a whole number, like [`Self::growth_cost`]:
    /// `Online.scale(25.0)` is 12.5 and the price is 12. Of the 250 live games
    /// since 2026-12-12 whose log shows the offer, 232 were offered it at 12
    /// Faith, and `civvis-t12-20261222T085007Z` went 13 -> 1 on founding. The
    /// half point cost 221 of them one turn and that game 25: its God-King
    /// left the deck at 12 Faith, so 12.5 never came.
    pub fn pantheon_faith_cost(&self) -> f64 {
        self.game_speed.scale(PANTHEON_FAITH_STANDARD).floor()
    }

    pub fn standard_duration(&self, turns: u32) -> u32 {
        self.game_speed.scale_turns(turns)
    }

    /// Turns a Governor spends settling in: `establish_turns`, at any speed.
    ///
    /// Online keeps the five turns of `GOVERNOR_BASE_TURNS_TO_ESTABLISH`, and
    /// Victor (`TransitionStrength` 150) still takes three: in
    /// `civvis-t11-20261212T012206Z` the host's `GetTurnsToEstablish()` reads 3
    /// from t117 through t120, and `IsEstablished()` first turns true at t120.
    /// No table and nothing in the game's library scales it for the others.
    pub fn governor_establishment_turns(&self, establish_turns: u32) -> u32 {
        establish_turns
    }

    /// Distance along the world's own shape: wrapped hex distance on the
    /// cylindrical scripts, steps around the globe on Planet.
    #[inline]
    pub fn wdist(&self, a: Pos, b: Pos) -> i32 {
        self.map.distance(a, b)
    }

    /// [`Self::wdist`] that stops measuring at `cap`: the true distance up to
    /// it and `cap + 1` beyond. For a rule that only compares against `cap`.
    #[inline]
    pub fn wdist_capped(&self, a: Pos, b: Pos, cap: i32) -> i32 {
        self.map.distance_capped(a, b, cap)
    }

    /// In-map neighbors, across the wrap seam or around the globe.
    #[inline]
    pub fn nbrs(&self, p: Pos) -> hex::Neighbors {
        self.map.neighbors(p)
    }

    /// Every in-map tile within `r` steps of `c`.
    pub fn wdisk(&self, c: Pos, r: i32) -> Vec<Pos> {
        self.map.disk(c, r)
    }

    /// The world's tiles exactly `r` steps out. See [`WorldMap::ring`].
    pub fn wring(&self, c: Pos, r: i32) -> Vec<Pos> {
        self.map.ring(c, r)
    }
}

/// Terrain heights for one visibility sweep, indexed by tile.
///
/// Working out how tall a hex stands means asking whether it is a mountain,
/// whether its feature is a Natural Wonder, and whether a City Center or
/// Encampment looks out from it. Every ray that crosses a hex asks the same
/// question, and a player's sweep runs a ray from every unit to every tile in
/// sight, so the same handful of answers were being recomputed thousands of
/// times a turn. They are pure functions of the map, so the sweep keeps them.
///
/// An empty field memoizes nothing, which is what a one-off ray — a combat
/// line of sight, say — wants: filling a per-tile table costs more than the
/// two lookups it would save.
struct HeightField {
    /// The state of the world this sweep is reading. Worked out once when
    /// the sweep starts rather than per unit.
    stamp: u64,
    /// How many tiles a table would need, or zero for a sweep that memoizes
    /// nothing. The tables themselves are only built if something asks for a
    /// height — a sweep whose every unit is already cached never does.
    tiles: usize,
    sight: Vec<i16>,
    /// Blocker heights for a viewer who sees through woods, and for one who
    /// does not. Woods are the only thing the two disagree about.
    open: Vec<i16>,
    wooded: Vec<i16>,
}

/// One immutable answer to the question "what can this seat see right now?".
///
/// The expensive part of a visibility refresh is the terrain-aware ray walk,
/// not publishing the answer into fog memory.  The sight inputs are stamped
/// independently of the world turn, so a seat whose units, cities, diplomacy,
/// or host-provided sight did not change can reuse this compact bit frame even
/// when the turn counter (and therefore remembered-tile stamps) advances.
#[derive(Clone)]
struct VisionFrame {
    input_stamp: u64,
    visible: Arc<TileBits>,
}

/// The folded suzerain-of-every-minor map, beside the diplomacy epoch (see
/// `Game::diplomacy_epoch`) it was built from.
type SuzerainMapCache = std::cell::RefCell<Option<(u64, BTreeMap<usize, Option<usize>>)>>;
/// Everything `suzerain_of` reads: the players' envoys and governors, the
/// cities their governors sit in, and the turn their establishment counts
/// from. Players and cities bump their counters at every mutable access.
type SuzerainStamp = (u64, u64, u32);
type SuzerainStable = std::cell::RefCell<Option<(SuzerainStamp, Vec<Option<Option<usize>>>)>>;

/// Per-seat derived rules indices, tech/civic bitsets, and pre-summed policy
/// totals, keyed by per-seat non-sight mutation epoch and rules `Arc` identity.
#[derive(Clone)]
struct PlayerFastEntry {
    epoch: u64,
    rules: Arc<Rules>,
    civ: String,
    is_minor: bool,
    is_barbarian: bool,
    pantheon: Option<String>,
    government: Option<String>,
    civ_idx: Option<usize>,
    uses_civ6: bool,
    pantheon_idx: Option<usize>,
    gov_idx: Option<usize>,
    era: usize,
    tech_bits: u128,
    civic_bits: u128,
    techs_snapshot: Vec<Name>,
    civics_snapshot: Vec<Name>,
    policies_snapshot: Vec<Name>,
    policy_key_mask: u64,
    policy_totals: Option<Vec<(Name, f64)>>,
}

pub(crate) struct TechCivicEraTable {
    tech_era: Vec<u8>,
    civic_era: Vec<u8>,
}

impl TechCivicEraTable {
    fn build(rules: &Rules) -> Self {
        let tech_era = rules
            .techs
            .values()
            .map(|spec| spec.era.min(u8::MAX as usize) as u8)
            .collect();
        let civic_era = rules
            .civics
            .values()
            .map(|spec| spec.era.min(u8::MAX as usize) as u8)
            .collect();
        Self {
            tech_era,
            civic_era,
        }
    }
}

#[inline]
fn with_tech_civic_era_table<R>(rules: &Rules, f: impl FnOnce(&TechCivicEraTable) -> R) -> R {
    f(rules
        .tech_civic_era_table
        .get_or_init(|| TechCivicEraTable::build(rules)))
}
/// Per-pid shared-vision viewer sets, beside the diplomacy epoch they were
/// built from. Indexed by pid; a pid nobody has asked about this epoch keeps
/// its slot `None` rather than being folded speculatively.
type ViewersCache = std::cell::RefCell<Option<(u64, Vec<Option<BTreeSet<usize>>>)>>;

/// Inputs whose changes can make a cached final visibility signature stale.
/// They are intentionally broader than that signature itself: per-seat unit
/// sight epochs are checked beside each seat's cached stamp so moving one
/// player's unit leaves every other seat's stamp warm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VisionInputMemoKey {
    geometry: u64,
    diplomacy: u64,
    spies: u64,
    arena_no_fog: bool,
}

/// Per-pid final visibility-input signatures, beside the conservative inputs
/// that produced them. The final signature is what validates a `VisionFrame`;
/// this cache only avoids rebuilding it on an unchanged world.
type InputStampCache = std::cell::RefCell<Option<(VisionInputMemoKey, Vec<Option<u64>>)>>;

/// Runtime-only per-seat visibility frames.  A cloned game inherits its
/// parent's, because each frame carries the stamp of every input the
/// derivation reads: a branch that moves its sight sources before its first
/// read restamps and recomputes, and one that does not would have derived the
/// same bitset.  The cache is deliberately separate from [`VisionCache`],
/// whose entries are per-unit ray answers and are merged from worker worlds.
#[derive(Default)]
struct VisionFrameCache {
    frames: std::cell::RefCell<Vec<Option<VisionFrame>>>,
    /// Frame hits used to rebuild their full per-viewer signature before they
    /// could discover that the `TileBits` was reusable. Keep that signature
    /// per seat behind broad, mutation-safe inputs instead.
    input_stamps: InputStampCache,
    /// Per-seat `(units_epoch, solo_viewer)` paired with `input_stamps` so
    /// moving one player's unit only invalidates seats that actually view it.
    input_stamp_unit_epochs: std::cell::RefCell<Vec<(u64, bool)>>,
    /// Map writes also cover roads, improvements, and ownership, none of
    /// which alter a sight ray.  Re-fold the small sight-relevant tile view
    /// once per map epoch so those unrelated writes do not evict every seat's
    /// frame.
    map_geometry: std::cell::RefCell<Option<MapGeometry>>,
    /// Per-viewer unit-source stamps paired with `unit_stamp_epochs` so moving
    /// one player's unit only advances that owner's sight epoch and leaves
    /// every other viewer's stamp warm across steps and refreshes.
    unit_stamps: std::cell::RefCell<Option<(u64, Vec<u64>)>>,
    unit_stamp_epochs: std::cell::RefCell<Vec<u64>>,
    /// Every minor's current suzerain, folded once per diplomacy epoch
    /// instead of once per single-seat vision ask.  `suzerain_of` is cheap
    /// once the relationship is known, but `suzerain_input_map` used to
    /// allocate this `BTreeMap` fresh on every `player_vision_frame` call.
    suzerain_map: SuzerainMapCache,
    /// Per-pid shared-vision viewer sets — team, military-alliance, and live
    /// emergency partners — folded lazily per pid the first time a
    /// diplomacy epoch asks for it. `visibility_viewers` used to allocate a
    /// fresh `BTreeSet` on every ask even when nothing diplomatic had moved.
    viewers: ViewersCache,
    /// Per seat: the sight it has from everything but its units, under the
    /// key of what that reads (`Game::standing_sight`).
    standing: std::cell::RefCell<Vec<Option<StandingSight>>>,
    /// Per seat: branch-local memo of tiles already checked for unmet contacts
    /// while no foreign unit or border moved (`Game::record_contacts_in_sight_bounded`).
    contacts: std::cell::RefCell<Vec<Option<ContactsMemo>>>,
    /// Memoized content hash of the diplomatic/suzerainty/alliance fields
    /// visibility actually reads, keyed on `(players.epoch_beyond_sight, turn,
    /// cities.location_stamp)` so unrelated gold/faith/tech/counter writes do
    /// not flush `input_stamps`, `viewers`, or `suzerain_map`.
    diplomacy_content: std::cell::RefCell<Option<(u64, u32, u64, u64)>>,
}

/// One seat's contact-scan coverage while all unmet units and borders stay put.
#[derive(Default)]
struct ContactsMemo {
    unmet_mask: u64,
    unmet_units_epoch: u64,
    land_gen: u64,
    map_len: usize,
    slot_ptr: usize,
    full_frame_stamp: Option<u64>,
    checked_sight: TileBits,
    unmet_land: Vec<(u8, u32)>,
}

/// One seat's kept standing sight: the key it was drawn under, and the bits.
type StandingSight = (u64, Arc<TileBits>);

/// What `Game::map_vision_geometry_stamp` folded, kept tile by tile so a
/// write is folded again only where it landed.
///
/// ★★ THE WHOLE MAP, FOR ONE FARM. The fold read every tile of the map
/// whenever any tile was opened for writing, and the map is opened for a
/// road, an improvement, a border tile or a pillage, none of which this fold
/// even changes on most tiles: 1.2% of a gene-screen game. Now each tile's
/// sight fields are mixed into a key of their own, the stamp is their
/// wrapping sum, and a later ask re-mixes only the tiles the grid's write log
/// lists since (`TileGrid::writes_since`). When the log cannot say, as after
/// a branch's own history or a whole-map write, the map is folded afresh.
#[derive(Clone)]
struct MapGeometry {
    /// The grid's epoch and write chain the sum describes.
    epoch: u64,
    chain: u64,
    /// Each tile's key, in the grid's own order. Shared with clones until one
    /// of them refolds a tile.
    tiles: Arc<Vec<u64>>,
    /// The wrapping sum of `tiles`.
    sum: u64,
    /// The tiles whose key a refold changed, each with `sum` just after, most
    /// recent last; at most [`MAP_GEOMETRY_CHANGES`]. Empty in a fold built
    /// afresh. See [`MapGeometry::changed_since`].
    changes: Arc<Vec<(u64, Pos)>>,
    /// `sum` just before the first of `changes`: the sum the fold was built
    /// at, or the one left by the last change it has since forgotten.
    changes_base: u64,
}

/// How many changed tiles [`MapGeometry`] remembers.
const MAP_GEOMETRY_CHANGES: usize = 256;

impl MapGeometry {
    /// The tiles whose sight key changed since `sum` was this fold's sum, if
    /// this fold remembers it: an empty list when it is the sum now, `None`
    /// when it is not in the remembered changes (the fold was rebuilt, or
    /// more has changed than it keeps).
    fn changed_since(&self, sum: u64) -> Option<Vec<Pos>> {
        if sum == self.sum {
            return Some(Vec::new());
        }
        let from = match self.changes.iter().rposition(|(after, _)| *after == sum) {
            Some(at) => at + 1,
            None if sum == self.changes_base => 0,
            None => return None,
        };
        Some(self.changes[from..].iter().map(|(_, tile)| *tile).collect())
    }

    /// Remember that `tile`'s key changed, leaving the sum at `sum`.
    fn note_change(&mut self, sum: u64, tile: Pos) {
        let changes = Arc::make_mut(&mut self.changes);
        if changes.len() >= MAP_GEOMETRY_CHANGES {
            self.changes_base = changes[MAP_GEOMETRY_CHANGES / 2 - 1].0;
            changes.drain(..MAP_GEOMETRY_CHANGES / 2);
        }
        changes.push((sum, tile));
    }
}

impl Clone for VisionFrameCache {
    /// A branch inherits its parent's sight frames rather than starting cold.
    ///
    /// This is exact by construction, and the reason is the stamp: a frame is
    /// reused only when `vision_input_stamp_with_suzerains` still matches, and
    /// that stamp folds every input `player_vision` reads — map geometry, the
    /// viewer set, and each viewer's units, cities, suzerained city-states and
    /// spies. A branch that moves a sight source restamps and recomputes; one
    /// that does not would have derived the bitset it inherited. The fields
    /// `speculative_clone` changes — `track_fog_memory`, `track_war_ledger`,
    /// `visibility_suppressed`, `visibility_batch` — are read by neither the
    /// stamp nor the derivation.
    ///
    /// ⚠ Returning `Self::default()` here, as this did, made every speculative
    /// clone pay a cold cache. The tactical picker scores a candidate by
    /// cloning and applying, and `do_ranged`/`do_attack`/`do_city_strike` each
    /// ask `combat_target_visible` — so one full ray-cast per candidate, on a
    /// world discarded immediately afterwards.
    fn clone(&self) -> Self {
        Self {
            frames: std::cell::RefCell::new(self.frames.borrow().clone()),
            input_stamps: std::cell::RefCell::new(self.input_stamps.borrow().clone()),
            input_stamp_unit_epochs: std::cell::RefCell::new(
                self.input_stamp_unit_epochs.borrow().clone(),
            ),
            map_geometry: std::cell::RefCell::new(self.map_geometry.borrow().clone()),
            unit_stamps: std::cell::RefCell::new(self.unit_stamps.borrow().clone()),
            unit_stamp_epochs: std::cell::RefCell::new(self.unit_stamp_epochs.borrow().clone()),
            suzerain_map: std::cell::RefCell::new(self.suzerain_map.borrow().clone()),
            viewers: std::cell::RefCell::new(self.viewers.borrow().clone()),
            // Keyed by the content it was drawn from, so a branch may read
            // its parent's until something it reads moves.
            standing: std::cell::RefCell::new(self.standing.borrow().clone()),
            contacts: std::cell::RefCell::new(Vec::new()),
            diplomacy_content: std::cell::RefCell::new(*self.diplomacy_content.borrow()),
        }
    }
}

impl HeightField {
    const UNKNOWN: i16 = i16::MIN;

    fn none() -> HeightField {
        HeightField {
            stamp: 0,
            tiles: 0,
            sight: Vec::new(),
            open: Vec::new(),
            wooded: Vec::new(),
        }
    }

    fn for_map(stamp: u64, tiles: usize) -> HeightField {
        HeightField {
            stamp,
            tiles,
            sight: Vec::new(),
            open: Vec::new(),
            wooded: Vec::new(),
        }
    }

    /// The table for one kind of height, built on first use.
    fn table(tiles: usize, cache: &mut Vec<i16>) -> Option<&mut Vec<i16>> {
        if tiles == 0 {
            return None;
        }
        if cache.is_empty() {
            cache.resize(tiles, HeightField::UNKNOWN);
        }
        Some(cache)
    }
}

/// Mix a few numbers into one, for cache keys that must change whenever any
/// of their parts does.
#[inline]
fn vision_key(parts: &[u64]) -> u64 {
    vision_key_iter(parts.iter().copied())
}

#[inline]
fn vision_key_iter(parts: impl IntoIterator<Item = u64>) -> u64 {
    const SEED: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut key = SEED;
    for part in parts {
        key = (key ^ part).wrapping_mul(SEED);
        key ^= key >> 29;
    }
    vision_avalanche(key)
}

/// Spread every input bit over the whole word (MurmurHash3's `fmix64`).
///
/// Sight stamps are commutative wrapping sums of per-item keys (tiles,
/// cities, units), so an item may move without re-hashing the rest. A sum
/// is only as strong as its addends: one multiply after the last part
/// leaves a one-bit change (a unit stepping one tile along x, a hill, a
/// pillage) as a fixed difference of ±2^k·SEED, and two items stepping
/// the opposite way cancel about once in a million. Twelve-player Pangaea
/// hit it on turn 160: two Cuirassiers stepped apart and the seat was
/// handed the sight frame of where they had stood.
#[inline]
pub(crate) fn vision_avalanche(mut key: u64) -> u64 {
    key ^= key >> 33;
    key = key.wrapping_mul(0xff51_afd7_ed55_8ccd);
    key ^= key >> 33;
    key = key.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    key ^ (key >> 33)
}

/// The immutable entries of a [`VisionCache`].
///
/// A speculative branch normally changes one actor and then asks what the
/// whole seat can see.  The other units' rays remain valid, so keeping their
/// dense bitsets behind an `Arc` turns cloning the cache into a refcount bump;
/// the first miss in a branch clones only these small index vectors, not every
/// ray's bitset.  Entries themselves are immutable after installation.
#[derive(Clone, Default)]
struct VisionCacheEntries {
    by_unit: crate::fast_map::FastMap<u32, (u64, SharedSight)>,
}

/// What each unit could see, the last time anybody asked.
///
/// The cache key validates both the world's geometry (`stamp`) and the
/// individual sight source (`key`).  A copied cache is therefore safe in a
/// search branch: a moved source misses its own entry, while every unchanged
/// source reuses the ray it would derive again.  Entries stay in unit order so
/// the authoritative world can merge worker answers without walking a tree.
#[derive(Default)]
pub struct VisionCache {
    stamp: u64,
    entries: Arc<VisionCacheEntries>,
    /// Which wonders exist anywhere in the world. Deciding whether a city may
    /// start one asks this of every wonder in the ruleset, and answering it
    /// from scratch meant walking every city and every tile each time. This is
    /// deliberately branch-local: it is production state, not a unit ray.
    /// Kept under the world stamp it was built at, which is not the rays'
    /// stamp: a wonder is not part of a sight line.
    built_wonders: Option<(u64, BTreeSet<Name>)>,
    /// Rays by where they were cast from and how, under `stamp`: shared by
    /// [`Game::reveal`] and a unit whose own entry missed. See
    /// [`Game::rays_from`]. Branch-local, as `built_wonders` is, so a clone
    /// never copies it.
    rays_at: RaysAt,
    /// Per-owner unioned unit sight cached under `(stamp, tiles_len, owner_sight_epoch)`.
    /// Branch-local (cleared on clone/reset) so non-moving viewers (suzerained
    /// city-states, allies, and seats whose cities/borders moved instead of
    /// units) hit in O(1) without rescanning or hashing their unit roster.
    unit_unions: Vec<Option<(usize, u64, SharedSight)>>,
}

/// [`VisionCache::rays_at`]: the rays, and the sight geometry they answer for.
#[derive(Default)]
struct RaysAt {
    rays: crate::fast_map::FastMap<RayAt, SharedSight>,
    /// The parts of `VisionCache::stamp`, when the cache was moved to it by
    /// [`VisionCache::rebase`]. `None` after a plain reset, and in a fresh
    /// clone: the next change of stamp then has nothing to compare with and
    /// drops every ray, as every change of stamp once did.
    geometry: Option<SightGeometry>,
}

/// The sight geometry's stamp, in the parts a ray reads differently.
///
/// `map` is the sum of every tile's own sight key that
/// `Game::map_vision_geometry_stamp` keeps ([`MapGeometry::sum`]); the fold
/// can say which tiles changed since an earlier sum, and a ray reads only the
/// tiles within its reach of where it was cast. `rest` is everything else the
/// stamp folds: the map's size and shape, arena and fog, any change to which
/// can reach every ray, and last the cities' sight stamp. `cities` is what
/// that stamp folds, city by city and with where each fact stands
/// ([`Game::city_sight_spots`]): a ray reads a city only through the tiles it
/// stands on, so a city's change reaches only rays near them.
#[derive(Clone)]
struct SightGeometry {
    map: u64,
    rest: [u64; 6],
    cities: Arc<Vec<CitySightSpots>>,
}

/// Whether the ray cast from a position at a radius may be kept across a
/// [`VisionCache::rebase`].
type KeepRay<'a> = &'a dyn Fn(&Pos, i32) -> bool;

/// One city's sight facts, folded, and the tiles they stand on: its centre,
/// its districts and its defended districts. By city id.
struct CitySightSpots {
    city: u32,
    key: u64,
    tiles: Vec<Pos>,
}

/// Everything [`Game::visible_tiles_from`] reads besides the sight geometry,
/// whose stamp the cache holding these is kept under.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct RayAt {
    origin: Pos,
    radius: i32,
    viewer_height: i32,
    see_through_woods: bool,
    flying: bool,
}

impl Clone for VisionCache {
    /// A visibility answer is immutable and lookup validates its exact map
    /// stamp plus the source's position, sight and elevation key.  A branch
    /// can therefore share the parent table until its first newly-derived ray
    /// needs copy-on-write storage; clearing it here made tactical clones
    /// re-cast every stationary unit's sight ray after one actor moved.
    fn clone(&self) -> Self {
        Self {
            stamp: self.stamp,
            entries: Arc::clone(&self.entries),
            built_wonders: None,
            rays_at: Default::default(),
            unit_unions: Vec::new(),
        }
    }
}

/// The player-independent half of a monopoly answer.
///
/// This owns interned resource names so a context can be retained across the
/// many ordinary unit actions in one turn. The context is derived state, not
/// game state: `QueryCache` drops it before a mutation that can change a
/// resource's world count, connected ownership, or city-state patronage.
#[derive(Clone)]
struct MonopolyContext {
    /// Every resource's count on the map. Only ever asked by resource, so
    /// hashed (as `connected` is).
    world_counts: crate::fast_map::FastMap<Name, i32>,
    /// Each player's suzerained city-states, whose holdings count as theirs.
    minors: Vec<Vec<usize>>,
    /// Each player's connected holdings, by resource.
    connected: Vec<crate::fast_map::FastMap<Name, i32>>,
    /// Each player's luxuries held at 60% or more of the world's copies, in
    /// ruleset order, as `(resource, world total, copies held)`: every term
    /// of a Monopoly but the tech or civic that reveals the resource, which
    /// is a fact about the player and is asked when the list is read.
    held: Vec<Vec<(Name, i32, i32)>>,
    /// The map and the city roster as the two walks read them, so the next
    /// build can keep a walk whose inputs have not moved.
    read: MonopolyInputs,
}

/// The tile grid's epoch and write chain, and the city roster's generation:
/// every write to a tile moves the first two (`TileGrid::note_write`) and
/// every mutable city accessor the third (`Cities::invalidate`).
#[derive(Clone, Copy, PartialEq, Eq)]
struct MonopolyInputs {
    tiles: (u64, u64),
    cities: u64,
}

/// Memoized answers to expensive read-only queries.
///
/// Most entries live only while a [`QueryMemo`] guard is held. The production
/// catalog and monopoly census are deliberately retained between those short
/// read-only scopes and are invalidated at their respective mutation
/// boundaries.
///
/// For the guard-scoped entries, the guard borrows the game immutably, so the
/// borrow checker — not a hand-written stamp over the citizen plan, worked
/// tiles, districts, buildings, techs, policies, religion and wonders — is
/// what guarantees the cache cannot go stale. Nothing can reach a `&mut Game`
/// while one of those entries is live.
type GreatWorksByCity = BTreeMap<u32, BTreeMap<String, usize>>;
const GREAT_WORK_COUNTERS: [(&str, &str); 6] = [
    ("writing", "great_work:writing"),
    ("art", "great_work:art"),
    ("religious_art", "great_work:religious_art"),
    ("artifact", "great_work:artifact"),
    ("music", "great_work:music"),
    ("relic", "great_work:relic"),
];
type HousedWorksByPlayer = crate::fast_map::FastMap<usize, Arc<GreatWorksByCity>>;
type GreatWorkPiecesByCity = BTreeMap<u32, Vec<GreatWorkPiece>>;
type HousedPiecesByPlayer = crate::fast_map::FastMap<usize, Arc<GreatWorkPiecesByCity>>;
type GreatWorkSlotsByPlayer = crate::fast_map::FastMap<usize, Vec<(u32, String)>>;
type GreatWorkHousing = crate::fast_map::FastMap<(usize, String, usize), bool>;
type WonderEffectsByPlayer =
    crate::fast_map::FastMap<usize, crate::fast_map::FastMap<crate::name::Name, f64>>;
type NationalParksByPlayer = crate::fast_map::FastMap<usize, Vec<(u32, [Pos; 4])>>;
type RegionalSlotsByPlayer = crate::fast_map::FastMap<usize, Arc<Vec<RegionalSlot>>>;
type TerritoryAccessByClass = crate::fast_map::FastMap<(usize, u8), Arc<Vec<bool>>>;

/// One active regional building of an empire and the ground it reaches, in
/// the empire's city then building order. What it sends is still read per
/// receiving city, from the ruleset and the source's Power.
#[derive(Clone, Copy, Debug)]
struct RegionalSlot {
    source: u32,
    building: Name,
    origin: Pos,
    range: i32,
    /// What Great People added to it, on top of the ruleset's own amounts.
    production: f64,
    amenity: f64,
    /// James Watt's 2 on a Factory. Only the city that has it is paid them.
    at_home: f64,
}

/// Memoized `unit_purchase_cost_for_formation` answers for one `QueryMemo`
/// guard: keyed on (player, city, unit kind, formation, gold?) → price.
/// Only keyed lookups read this cache; action order comes from the ruleset
/// sweep. Hashing the interned name avoids ordering it by ruleset text.
/// Hashed with the crate's fast hasher: a lookup is asked for every price a
/// purchase loop quotes, and SipHash was most of the lookup.
type PurchasePriceMemo = crate::fast_map::FastMap<(usize, u32, Name, u8, bool), Option<f64>>;

/// Answer `key` from one query-memo slot, or compute it and keep it there.
///
/// Every slot of [`QueryCache`] is `None` outside a [`Game::query_memo`]
/// scope, when every ask computes afresh, and a table inside one, filled by
/// the first ask for each key. No borrow of the slot is held while `compute`
/// runs, so it may consult this slot or any other. This is the lookup the
/// engine's memoised reads used to write out one by one.
#[inline]
pub(crate) fn remembered<K, V: Clone, M: MemoMap<K, V>>(
    slot: &std::cell::RefCell<Option<M>>,
    key: K,
    compute: impl FnOnce() -> V,
) -> V {
    if let Some(value) = slot.borrow().as_ref().and_then(|memo| memo.recall(&key)) {
        return value.clone();
    }
    let value = compute();
    if let Some(memo) = slot.borrow_mut().as_mut() {
        memo.keep(key, value.clone());
    }
    value
}

/// A map a memo scope keeps its answers in: asked by key, never walked.
pub(crate) trait MemoMap<K, V> {
    fn recall(&self, key: &K) -> Option<&V>;
    fn keep(&mut self, key: K, value: V);
}

impl<K: Ord, V> MemoMap<K, V> for BTreeMap<K, V> {
    fn recall(&self, key: &K) -> Option<&V> {
        self.get(key)
    }

    fn keep(&mut self, key: K, value: V) {
        self.insert(key, value);
    }
}

impl<K: std::hash::Hash + Eq, V> MemoMap<K, V> for crate::fast_map::FastMap<K, V> {
    fn recall(&self, key: &K) -> Option<&V> {
        self.get(key)
    }

    fn keep(&mut self, key: K, value: V) {
        self.insert(key, value);
    }
}

/// Kept trade-route walks by their two ends. See `Game::route_walk`.
type RouteWalks = crate::fast_map::FastMap<(Pos, Pos), std::sync::Arc<[Pos]>>;

/// The movement floods [`Game::threat_reach`] has already answered, and the
/// board they were answered on.
///
/// ★★ THE SAME RIVAL FLOODED FOR EVERY UNIT THAT LOOKS AT IT. A spreader
/// stepping on a Religion seat's turn asks where every visible rival Apostle
/// and every visible raider could stand (`theological_threats`,
/// `religious_raider_threats`), and asks again in each rule it tries before
/// one acts — the evasion, the march, the charting goal. Nothing between
/// those asks moves a unit, so on a Deity gene screen 78% of the floods
/// repeated one already taken on the identical board; `threat_reach` was
/// 8.2% of the game.
///
/// A flood reads the map, the units, the players, the cities, who is at war,
/// the open-borders deals, the emergencies, the turn and a few facts a live
/// host reports (see [`ThreatReachStamp`]). The map, the
/// players and the cities are wrappers whose every write route moves a
/// counter, the same counters the sight frames and `Game::units_fold_kept`
/// already trust; the rest are public fields with no counter, so they are
/// kept by value and compared whole. Kept by value rather than hashed: a
/// stamp that matches names the same board, not merely a probably-same one.
///
/// ★★ THE UNITS ARE ANSWERED PER FLOOD, AND THE PLAYERS WITHOUT THEIR
/// SIGHT. Every flood runs inside a decision view, where the seat steps its
/// own units between asks: each step moved the roster's counter, and its
/// sight sweep moved the players' counter, so a site-bench game threw away
/// 90 thousand floods that a fresh flood then answered with the same tiles,
/// 98% of all it took. A flood reads the units in exactly three ways (see
/// [`KeptThreatReach`]), so each keeps those units and is answered again
/// while they stand as they stood; and it reads no seat's sight memory, so
/// the players are compared by [`Players::epoch_beyond_sight`].
///
/// Lives in [`QueryCache`], so a clone (every speculative branch) starts with
/// nothing kept and can never be answered from its parent's history.
#[derive(Default)]
pub(crate) struct ThreatReaches {
    stamp: Option<ThreatReachStamp>,
    reaches: crate::fast_map::FastMap<u32, KeptThreatReach>,
    /// [`Game::reachable`]'s answers, kept the same way. Its flood reads the
    /// board exactly as a threat flood does and, without `through_units`,
    /// also the occupants of each tile it tries to enter and of each tile it
    /// may stop on; every such tile is in the kept region, which reaches two
    /// past the flood. On a site-bench game 37% of all `reachable` asks
    /// were answered again on a board that had not moved for them.
    stops: crate::fast_map::FastMap<u32, KeptThreatReach>,
}

/// Which of [`ThreatReaches`]' two tables an ask reads.
#[derive(Clone, Copy)]
enum KeptFloodKind {
    Threat,
    Stops,
}

impl ThreatReaches {
    fn floods(
        &mut self,
        kind: KeptFloodKind,
    ) -> &mut crate::fast_map::FastMap<u32, KeptThreatReach> {
        match kind {
            KeptFloodKind::Threat => &mut self.reaches,
            KeptFloodKind::Stops => &mut self.stops,
        }
    }
}

/// One kept flood, and every unit it read.
///
/// A flood of unit `u` from where it stands reads other units in three
/// ways, and only these:
/// - `u` itself and the unit linked to it, in full (its kind, moves,
///   promotions, formation, zone-of-control state);
/// - the occupants of tiles near the flood: `in_enemy_zoc_for` reads the
///   neighbours of each tile the flood tries to enter, which are within two
///   tiles of a tile it reached, and the movement terms (`move_terms`,
///   `adjacent_support_effect`) read the tiles next to `u`;
/// - the fighters flying a patrol, wherever they are (`air_patrols`).
///
/// With `through_units`, which every threat flood passes, the step test
/// returns before it reads who stands on the tile entered.
struct KeptThreatReach {
    reach: Arc<[Pos]>,
    /// [`Units::vision_epoch`] when the units below were last found as kept,
    /// so a second ask between two writes compares one number.
    units_epoch: u64,
    /// `u`, then the unit linked to it if any, as the flood read them.
    movers: Vec<Arc<Unit>>,
    /// Every tile index within two of `u`'s tile or of a tile the flood
    /// reached, stored as dense `TileGrid` indices (valid under the matching
    /// `ThreatReachStamp::tiles` epoch/chain).
    region: Box<[u32]>,
    /// The occupants of `region`, tile by tile in its order.
    occupants: Vec<Arc<Unit>>,
    patrols: AirPatrols,
    /// For a kept [`Game::reachable`] answer, the parents of its flood once
    /// someone walked back from it (`Game::pass_through_destination`). They
    /// are read from the same board by the same relaxation as the stops, so
    /// they hold exactly when the stops do.
    parents: Option<Arc<pathfinding::FloodParents>>,
}

impl KeptThreatReach {
    /// Whether every unit this flood read still stands as it was read. A unit
    /// is the same when it is the very value read, which a write cannot
    /// change in place while this keeps it, or an equal one.
    fn units_hold_for(&self, g: &Game, uid: u32) -> bool {
        let same = |kept: &Arc<Unit>, now: &Arc<Unit>| Arc::ptr_eq(kept, now) || **kept == **now;
        let Some(mover) = g.units.get_shared(&uid) else {
            return false;
        };
        let peer = mover.linked_to.and_then(|peer| g.units.get_shared(&peer));
        let movers_hold = match (self.movers.as_slice(), peer) {
            ([kept], None) => same(kept, mover),
            ([kept, kept_peer], Some(peer)) => same(kept, mover) && same(kept_peer, peer),
            _ => false,
        };
        if !movers_hold {
            return false;
        }
        let mut kept = self.occupants.iter();
        for &idx in self.region.iter() {
            for id in g.occ.get_index(idx as usize) {
                let Some(now) = g.units.get_shared(id) else {
                    return false;
                };
                if !kept.next().is_some_and(|kept| same(kept, now)) {
                    return false;
                }
            }
        }
        kept.next().is_none() && {
            let patrols = g.air_patrols();
            Arc::ptr_eq(&patrols, &self.patrols) || *patrols == *self.patrols
        }
    }
}

/// A trade deal as [`Game::has_open_borders`] reads it: who offers, who
/// asks, when it ends, and whether each side grants open borders.
type OpenBorderDeal = (usize, usize, u32, bool, bool);

/// The deals of `g` that grant open borders either way, in order. A deal
/// granting none never opens a border, so it is no input to a flood.
fn open_border_deals(g: &Game) -> impl Iterator<Item = OpenBorderDeal> + '_ {
    g.active_trade_deals
        .iter()
        .filter(|deal| deal.offer.open_borders || deal.request.open_borders)
        .map(|deal| {
            (
                deal.from,
                deal.to,
                deal.ends,
                deal.offer.open_borders,
                deal.request.open_borders,
            )
        })
}

/// Everything [`Game::threat_reach`] reads but the units, as
/// [`ThreatReaches`] keeps it. See [`KeptThreatReach`] for those.
struct ThreatReachStamp {
    rules: Arc<Rules>,
    turn: u32,
    tiles: (u64, u64),
    players: u64,
    cities: u64,
    map_script: MapScript,
    game_speed: GameSpeed,
    plays_to_the_last_civ: bool,
    barb_pid: Option<usize>,
    at_war: BTreeSet<(usize, usize)>,
    /// Of the trade deals, only the open-border grants: the flood reads deals
    /// through [`Game::has_open_borders`] alone, which asks who grants whom
    /// open borders and until when. Comparing every deal in full (luxury
    /// names, Great Works, gold) at each ask cost 0.4% of a gene-screen game.
    open_border_deals: Vec<OpenBorderDeal>,
    active_emergencies: Vec<Emergency>,
    /// What a live host or planning view says about the board that the flood
    /// reads (`closed_borders`, `great_person_plots`, `rock_band_barred_hosts`,
    /// `observed_builders_avoid_mountains`, `host_unit_facts`). `player_decision_view`
    /// populates `closed_borders` with hundreds of foreign border plots on every
    /// self-play turn, so sharing `Arc<HostMirror>` lets `holds_for` answer via
    /// `Arc::ptr_eq` instead of cloning and comparing the `BTreeSet<Pos>`.
    host: Arc<HostMirror>,
}

impl ThreatReachStamp {
    fn of(g: &Game) -> Self {
        Self {
            rules: Arc::clone(&g.rules),
            turn: g.turn,
            tiles: (g.map.tiles.epoch(), g.map.tiles.write_chain()),
            players: g.players.epoch_beyond_sight(),
            cities: g.cities.generation(),
            map_script: g.map_script,
            game_speed: g.game_speed,
            plays_to_the_last_civ: g.plays_to_the_last_civ(),
            barb_pid: g.barb_pid,
            at_war: g.at_war.clone(),
            open_border_deals: open_border_deals(g).collect(),
            active_emergencies: g.active_emergencies.clone(),
            host: Arc::clone(&g.host),
        }
    }

    /// Whether `g` is still the board this stamp was taken on. The counters
    /// are compared first: they are what moves between most asks.
    fn holds_for(&self, g: &Game) -> bool {
        self.tiles == (g.map.tiles.epoch(), g.map.tiles.write_chain())
            && self.players == g.players.epoch_beyond_sight()
            && self.cities == g.cities.generation()
            && self.turn == g.turn
            && Arc::ptr_eq(&self.rules, &g.rules)
            && self.barb_pid == g.barb_pid
            && self.game_speed == g.game_speed
            && self.plays_to_the_last_civ == g.plays_to_the_last_civ()
            && self.map_script == g.map_script
            && self.at_war == g.at_war
            && open_border_deals(g).eq(self.open_border_deals.iter().copied())
            && self.active_emergencies == g.active_emergencies
            && (Arc::ptr_eq(&self.host, &g.host)
                || (self.host.closed_borders == g.host.closed_borders
                    && self.host.great_person_plots == g.host.great_person_plots
                    && self.host.rock_band_barred_hosts == g.host.rock_band_barred_hosts
                    && self.host.observed_builders_avoid_mountains
                        == g.host.observed_builders_avoid_mountains
                    && (Arc::ptr_eq(&self.host.host_unit_facts, &g.host.host_unit_facts)
                        || *self.host.host_unit_facts == *g.host.host_unit_facts)))
    }
}

pub(crate) struct GovernorEffectSource {
    governor: Name,
    base: f64,
    promos: Box<[(Box<str>, f64)]>,
}

type GovernorSourceList = Box<[GovernorEffectSource]>;

/// Precomputed governor establishment turns and per-effect base/promotion
/// values, cached once on `Rules` via `DerivedRuleCache`.
pub(crate) struct GovernorEffectTable {
    establish_turns: Vec<u32>,
    by_effect: Vec<GovernorSourceList>,
}

impl GovernorEffectTable {
    #[inline]
    pub(crate) fn get(rules: &Rules) -> &Self {
        rules
            .governor_effect_table
            .get_or_init(|| Self::build(rules))
    }

    fn build(rules: &Rules) -> Self {
        let mut establish_turns = Vec::new();
        for (&gov_name, spec) in &rules.governors {
            let id = gov_name.id() as usize;
            if id >= establish_turns.len() {
                establish_turns.resize(id + 1, u32::MAX);
            }
            establish_turns[id] = spec.establish_turns;
        }
        let mut max_eff_id = 0usize;
        for (&eff_name, _) in &rules.effect_index.governors {
            max_eff_id = max_eff_id.max(eff_name.id() as usize + 1);
        }
        let mut lists: Vec<Vec<GovernorEffectSource>> =
            (0..max_eff_id).map(|_| Vec::new()).collect();
        for (&gov_name, spec) in &rules.governors {
            for (&eff_name, _) in &rules.effect_index.governors {
                let base = spec.effects.get_name(eff_name);
                let mut promos = Vec::new();
                for (promo, pspec) in &spec.promotions {
                    if let Some(val) = pspec.effects.get_name(eff_name) {
                        promos.push((promo.as_str().into(), val));
                    }
                }
                if base.is_some() || !promos.is_empty() {
                    lists[eff_name.id() as usize].push(GovernorEffectSource {
                        governor: gov_name,
                        base: base.unwrap_or(0.0),
                        promos: promos.into_boxed_slice(),
                    });
                }
            }
        }
        let by_effect = lists.into_iter().map(Vec::into_boxed_slice).collect();
        Self {
            establish_turns,
            by_effect,
        }
    }

    #[inline]
    fn source_for(&self, effect: Name, governor: Name) -> Option<&GovernorEffectSource> {
        self.by_effect
            .get(effect.id() as usize)?
            .iter()
            .find(|src| src.governor == governor)
    }
}

/// Precomputed per-unit melee strength, land-domain flag, combat reach tables,
/// defending promotion bonuses, era embarked strengths, and difficulty yield
/// percentages, cached once on `Rules` via `DerivedRuleCache`.
pub(crate) struct UnitPowerTable {
    strength: Vec<f64>,
    /// The rating the live host's military strength counts for each unit:
    /// the stronger of its melee and ranged strength (see
    /// [`Game::military_power`]).
    military_strength: Vec<f64>,
    is_land: Vec<bool>,
    ability: Vec<Option<unit_abilities::UnitAbility>>,
    pub(in crate::game) combat: combat::CombatRuleTables,
    defend_promo_slot: Vec<u8>,
    defend_promo_rows: Vec<[f64; 4]>,
    era_embarked_strength: [f64; 9],
    fascism_combat_strength: f64,
    deity_yield_pct: Option<Yields>,
}

impl UnitPowerTable {
    #[inline]
    pub(crate) fn get(rules: &Rules) -> &Self {
        rules.unit_power_table.get_or_init(|| Self::build(rules))
    }

    #[inline]
    pub(in crate::game) fn ability_of(&self, kind: Name) -> Option<unit_abilities::UnitAbility> {
        self.ability.get(kind.id() as usize).copied().flatten()
    }

    fn build(rules: &Rules) -> Self {
        let mut strength = Vec::new();
        let mut military_strength = Vec::new();
        let mut is_land = Vec::new();
        let mut ability = Vec::new();
        for (&name, spec) in &rules.units {
            let id = name.id() as usize;
            if id >= strength.len() {
                strength.resize(id + 1, 0.0);
                military_strength.resize(id + 1, 0.0);
                is_land.resize(id + 1, true);
                ability.resize(id + 1, None);
            }
            ability[id] = unit_abilities::UnitAbility::of_kind(name.as_str());
            strength[id] = spec.strength;
            military_strength[id] = Game::unit_military_strength(spec);
            is_land[id] = !matches!(spec.domain.as_deref(), Some("sea" | "air"));
        }
        let combat = combat::CombatRuleTables::build(rules);
        let defend_all = crate::name!("defend_all");
        let district_defense = crate::name!("district_defense");
        let rough_defense = crate::name!("rough_defense");
        let formation_combat = crate::name!("formation_combat");
        let mut defend_promo_slot: Vec<u8> = Vec::new();
        let mut defend_promo_rows: Vec<[f64; 4]> = Vec::new();
        for (&pname, spec) in &rules.promotions {
            if spec.effects.is_empty() {
                continue;
            }
            let r = [
                spec.effects.get_name(defend_all).unwrap_or(0.0),
                spec.effects.get_name(district_defense).unwrap_or(0.0),
                spec.effects.get_name(rough_defense).unwrap_or(0.0),
                spec.effects.get_name(formation_combat).unwrap_or(0.0),
            ];
            if (r[0] != 0.0 || r[1] != 0.0 || r[2] != 0.0 || r[3] != 0.0)
                && defend_promo_rows.len() < usize::from(u8::MAX)
            {
                let slot = defend_promo_rows.len() as u8;
                defend_promo_rows.push(r);
                let id = pname.id() as usize;
                if id >= defend_promo_slot.len() {
                    defend_promo_slot.resize(id + 1, u8::MAX);
                }
                defend_promo_slot[id] = slot;
            }
        }
        let mut era_embarked_strength = [0.0f64; 9];
        for (i, era_name) in crate::rules::ERA_NAMES.iter().enumerate() {
            if let Some(spec) = rules.eras.get(*era_name) {
                era_embarked_strength[i] = spec.embarked_strength;
            }
        }
        let fascism_combat_strength = rules
            .governments
            .get("fascism")
            .map_or(0.0, |spec| spec.effects.combat_strength);
        let deity_yield_pct = rules
            .difficulties
            .get("deity")
            .map(|spec| spec.ai_yield_pct);
        Self {
            strength,
            military_strength,
            is_land,
            ability,
            combat,
            defend_promo_slot,
            defend_promo_rows,
            era_embarked_strength,
            fascism_combat_strength,
            deity_yield_pct,
        }
    }
}

pub(in crate::game) const MEMO_ACTIVE_YIELDS: u8 = 1 << 0;
pub(in crate::game) const MEMO_ACTIVE_MOVEMENT: u8 = 1 << 1;

#[derive(Default)]
pub struct QueryCache {
    pub(in crate::game) memo_active: std::cell::Cell<u8>,
    yields: std::cell::RefCell<Option<crate::fast_map::FastMap<u32, Yields>>>,
    // Mali alone can change its city Production by switching between units
    // and other items. A menu sweep prices many items in the same city.
    alternate_production: std::cell::Cell<Option<(u32, f64)>>,
    // Appeal is read far more often than anything else in this cache: the
    // settle and district planners sweep whole regions of the map, and every
    // sweep asks the same tiles again. Measured over a 150-turn six-player
    // game, `tile_appeal` was called 1,240,472 times and 97.1% of those calls
    // recomputed an answer the engine had already produced for that tile that
    // turn -- 34 evaluations per tile per turn, of which one was new.
    appeal: std::cell::RefCell<Option<crate::fast_map::FastMap<Pos, i32>>>,
    /// `modeled_tile_yields` per plot.
    ///
    /// ★★★★ THE SAME PLOT PRICED TWICE PER CITY, EVERY TIME. One city-yield
    /// derivation asks every owned plot for its yields to plan the citizens,
    /// then asks the worked plots again to sum them; the 2026-09-26 profile
    /// put `modeled_tile_yields` at 7.6% of a ladder game's CPU, 2.2% of it
    /// that second ask. A plot's modeled yields read the map, its owner's
    /// techs, civics and policies and its neighbours — nothing a `&self`
    /// query can change — so the answer is kept for the memo scope, exactly
    /// like `appeal`.
    tile_yields: std::cell::RefCell<Option<crate::fast_map::FastMap<Pos, Yields>>>,
    /// `district_yields` per standing district. One city-yield derivation
    /// asks each of its districts three times — the citizen strategy, the
    /// citizen plan's fixed food, then the sum — and a district's yields
    /// read only the board, so the answer is kept for the memo scope like
    /// `tile_yields`.
    district_yields: std::cell::RefCell<Option<crate::fast_map::FastMap<(Name, Pos), Yields>>>,
    /// Includes the domain check, so a repeated terrain query need only read the memo.
    traversal: std::cell::RefCell<Option<crate::fast_map::FastMap<u32, Option<TraversalClass>>>>,
    /// Every unit currently flying a patrol, as `(owner, tile)`.
    ///
    /// ★★★★ A WHOLE-BOARD FACT ASKED ONCE PER NEIGHBOUR. `can_enter_past`
    /// walked `units` in full to find out whether an enemy fighter was
    /// patrolling the tile being stepped onto — and `flow_past` asks it for
    /// every neighbour of every tile it expands, so a single unit's movement
    /// flood scanned the world hundreds of times. The answer cannot change
    /// inside a `&self` query, so it is computed once per memo scope. Almost
    /// always empty: a patrol needs a fighter, and Flight is deep enough
    /// that most games never see one.
    air_patrols: std::cell::RefCell<Option<AirPatrols>>,
    /// Which improvements let a unit pass, indexed by [`Name::id`].
    ///
    /// ★★★★ A RULESET FACT ASKED PER TILE, BY STRING. `class_can_traverse`
    /// read `improvements[name].effects["passage"]` — a `BTreeMap<String,
    /// f64>` descent, so `memcmp` per level — for every tile of every
    /// movement flood. The rules do not change inside a game, let alone
    /// inside a query, so the answer is a table built once per memo scope
    /// and read with one array index.
    passage_improvements: std::cell::RefCell<Option<PassageTable>>,
    /// What each unit's movement costs before the tile is even named.
    ///
    /// ★★★★ A UNIT-WIDE FACT ASKED PER NEIGHBOUR, BY STRING. `flow_past`
    /// reaches `unit_step_cost`, `unit_max_moves_at` and
    /// `formation_enters_enemy_zoc` once for every neighbour of every tile it
    /// expands, and each of those descended a `BTreeMap<String, f64>` — one
    /// `memcmp` per level — for `woods_move_cost`, `hills_move_cost`,
    /// `amphibious`, `movement` and the rest, plus a seven-tile occupancy
    /// sweep for the support aura. None of it depends on the tile, so a flood
    /// over three hundred tiles asked the same questions three hundred times.
    /// The answers are computed once per unit per memo scope instead.
    movement: std::cell::RefCell<Option<crate::fast_map::FastMap<u32, MovementProfile>>>,
    /// Per-player pre-filtered unlocked & owned builder-buildable improvements
    /// split by water/land, shared across tile scans within a `QueryMemo`.
    builder_candidates: std::cell::RefCell<Option<BuilderCandidatesByPlayer>>,
    /// `Game::threat_reach` per unit, kept across scopes while nothing it
    /// reads has changed. See [`ThreatReaches`].
    threat_reaches: std::cell::RefCell<ThreatReaches>,
    amenities: std::cell::RefCell<Option<crate::fast_map::FastMap<u32, i64>>>,
    /// The city's modeled housing in this immutable query. Keep the
    /// observed host adjustment separate, as in `Game::city_housing`.
    housing: std::cell::RefCell<Option<crate::fast_map::FastMap<u32, HousingSources>>>,
    // `legal_purchase_actions_for_city` asks `unit_purchase_cost_for_formation`
    // for every unit kind in the ruleset, at all three formations and both
    // currencies, and `legal_actions_within`'s purchase family repeats the
    // same sweep, none of the asks sharing an answer. The price reads live
    // unit occupancy (`land_combat_purchase_slot_open`) and the production
    // queue head, both of which a caller can change without going through
    // `Game::apply` — `relocate` and a direct queue edit are `pub(crate)`,
    // and `land_combat_purchase_requires_an_unreserved_city_center_combat_layer`
    // exercises exactly that from a test. So this is scoped like `appeal` and
    // `movement`, not like `producible`: cached only for the life of one
    // `QueryMemo` guard, which is also the only span the codebase already
    // guarantees nothing mutates the world out from under a `&self` query.
    purchase_price: std::cell::RefCell<Option<PurchasePriceMemo>>,
    /// Per-player Builder work count within one immutable decision. Several
    /// production gates ask for the same empire census; keep the integer
    /// rather than copying citizen plans. Policy tracing bypasses it.
    worked_backlog: std::cell::RefCell<Option<crate::fast_map::FastMap<usize, usize>>>,
    /// Per player, the production-ground census the Builder quota reads
    /// (`BasicAi::production_tile_backlog`: worked and idle tiles a production
    /// improvement fits), within one immutable decision. A pass over the
    /// cities asks it once per city of the same empire. Policy tracing
    /// bypasses it, as it does `worked_backlog`.
    production_backlog: std::cell::RefCell<Option<crate::fast_map::FastMap<usize, (usize, usize)>>>,
    // Territory access depends only on `(unit.owner, access_class)` (normal,
    // ignores-closed-borders, or Rock Band), not on `unit.id`. Sharing one
    // entry per equivalence class avoids rebuilding identical access tables
    // for every unit of the same seat within a query scope.
    unit_territory_access: std::cell::RefCell<Option<TerritoryAccessByClass>>,
    // Four empire-wide derivations that callers reach for one city at a
    // time. Each is keyed by player, because that is the scope it is
    // computed over, not the scope it is read at.
    lux_alloc: std::cell::RefCell<Option<crate::fast_map::FastMap<usize, BTreeMap<u32, i64>>>>,
    lux_names: std::cell::RefCell<Option<crate::fast_map::FastMap<usize, BTreeSet<Name>>>>,
    housed_works: std::cell::RefCell<Option<HousedWorksByPlayer>>,
    housed_pieces: std::cell::RefCell<Option<HousedPiecesByPlayer>>,
    // A city-state's patron, which is a poll of every major's effective envoy
    // count. Deciding whether a step crosses a hostile border asks it, so a
    // route search asks it of the same city-state at every tile it considers.
    suzerain: std::cell::RefCell<Option<crate::fast_map::FastMap<usize, Option<usize>>>>,
    /// Names that might be living city-states. Used only to rule out a
    /// unique bonus while the query guard holds the roster immutable.
    city_state_names: std::cell::Cell<Option<u64>>,
    /// Epoch-validated copy of `city_state_names` for queries outside a memo.
    city_state_names_stable: std::cell::Cell<Option<(u64, u64)>>,
    /// Last computed `(owner, war_mask)` within the active `QueryMemo` scope
    /// (cleared when the outermost `QueryMemo` drops; immutable `&self` scope).
    war_mask_last: std::cell::Cell<Option<(usize, u64)>>,
    /// Per-seat cached rules indices, tech/civic bitsets, and policy totals,
    /// Arc-shared across speculative clones and copy-on-write on epoch refresh.
    player_fast: std::cell::RefCell<Vec<Option<Arc<PlayerFastEntry>>>>,
    // Every Great Work slot the empire owns, and whether one more work of a
    // kind would find a home. Deciding what a Builder or an Archaeologist may
    // do on a tile asks the second of these, and the answer is the same at
    // every tile.
    gw_slots: std::cell::RefCell<Option<GreatWorkSlotsByPlayer>>,
    gw_housing: std::cell::RefCell<Option<GreatWorkHousing>>,
    // What every regional building in the empire sends this city. Both its
    // yields and its Amenities are read through it, so a single valuation of
    // one city walks the whole empire's buildings twice.
    regional: std::cell::RefCell<Option<crate::fast_map::FastMap<u32, (Yields, f64)>>>,
    // Two facts the luxury allocation asks of every city while it values
    // the whole empire's Amenities. Each city's regional sources ask whether
    // every source city is powered, and each city's own Amenities walk every
    // owned tile of the empire looking for National Parks, so one allocation
    // repeated both empire-wide answers once per city.
    powered: std::cell::RefCell<Option<crate::fast_map::FastMap<u32, bool>>>,
    national_parks: std::cell::RefCell<Option<NationalParksByPlayer>>,
    // Where each empire's regional buildings stand and how far they reach.
    // Every city's regional effects walked every building of every city of
    // its owner to find them, so one luxury allocation walked them once per
    // city.
    regional_slots: std::cell::RefCell<Option<RegionalSlotsByPlayer>>,
    // Wonders are an empire-wide source, but city yields and rule gates ask
    // for one named effect at a time. Aggregate every effect for a player on
    // the first lookup in a memo scope so the same wonder set is not walked
    // once per effect key. The scope is what makes this safe: callers cannot
    // mutate a city or transfer a wonder while the guard is alive.
    wonder_effects: std::cell::RefCell<Option<WonderEffectsByPlayer>>,
    /// `tourism_components_per_turn` per player. A Culture seat's Trader prices
    /// every origin and destination pair, and each pair asks for the whole
    /// empire's Tourism.
    tourism: std::cell::RefCell<Option<crate::fast_map::FastMap<usize, (f64, f64)>>>,
    /// `tree_effect` per player and effect (the effect's interned id). Tile
    /// yields, traversal classes and formation checks ask the same few
    /// effects of the same seat over and over, and each answer walks the
    /// effect's source nodes through the seat's technology and civic sets.
    tree_effects: std::cell::RefCell<Option<crate::fast_map::FastMap<(usize, u32), f64>>>,
    /// The air-patrol list from the last unit-roster epoch it was built on.
    /// Every route search is its own memo scope, and on a 250-seat world each
    /// one walked every unit in the game to learn that nobody is patrolling.
    air_patrols_stable: std::cell::RefCell<Option<(u64, AirPatrols)>>,
    /// `suzerain_of` per city-state from the last moment nothing it reads
    /// changed. Most scopes follow an action that touched neither envoys nor
    /// cities, and the answer walks every major.
    suzerain_stable: SuzerainStable,
    /// Per-owner class-0 territory access table kept across queries while
    /// players/cities/turn/open-borders deals have not moved.
    unit_territory_access_stable: std::cell::RefCell<Option<TerritoryAccessStable>>,
    /// `domestic_tourists` per player. Each seat's victory tracker reads every
    /// rival's count and each count walks every player, which made one frame
    /// cubic in the number of civilizations.
    domestic_tourists: std::cell::RefCell<Option<crate::fast_map::FastMap<usize, i64>>>,
    // `note_first_monopoly_moments` runs after successful actions. Its answer
    // is player-independent until a connected resource, city owner, world
    // resource, or suzerainty changes, so retain the expensive census across
    // ordinary movement/combat-free actions instead of walking a Ludicrous
    // map once per action.
    monopoly_context: std::cell::RefCell<Option<Arc<MonopolyContext>>>,
    // The last census built, kept after an action clears `monopoly_context`.
    // Most actions that clear it write neither a tile nor a city — a research
    // or civic choice, a policy, a production change — so the next build
    // checks what each walk read and keeps the walks that cannot differ.
    monopoly_last: std::cell::RefCell<Option<Arc<MonopolyContext>>>,
    // A city production menu walks every unit, building, wonder, project and
    // district in the ruleset. Several city governors ask for that same menu
    // more than once before they commit an action (repairs, products, and
    // wonder fallbacks are separate passes), so retain the complete legal
    // catalog across those read-only decisions. A successful `Game::apply`
    // clears it: that normal mutation boundary can change any prerequisite,
    // queue, resource, or placement fact the catalog reads.
    //
    // Unlike the other entries this intentionally outlives `QueryMemo`. A
    // helper that opens and closes its own short memo must still share the
    // catalog with the next helper in the same decision; retaining it only
    // inside one guard would miss the duplicate scans this cache exists for.
    producible: std::cell::RefCell<BTreeMap<(usize, u32), Vec<Item>>>,
    // `city_yields` of every city the acting seat does not own, kept from one
    // read-only pass to the next while a driver has asked for it. See
    // [`Game::keep_rival_yields`], which is the whole contract; like
    // `producible` this intentionally outlives `QueryMemo`.
    rival_yields: std::cell::RefCell<KeptDerivations>,
    // The acting seat's own cities, when `Game::keep_own_yields` asks. A
    // separate map because more drops it: see `ActionReach`.
    own_yields: std::cell::RefCell<KeptDerivations>,
    // What the acting seat's governor settings were when `own_yields` was
    // derived: see `Game::own_settings_stamp`.
    own_yields_stamp: std::cell::Cell<u64>,
    // The tile-grid epoch `rival_yields` was derived under. A tile that
    // changed hands, was improved or was pillaged moves it, whoever wrote it.
    rival_yields_epoch: std::cell::Cell<u64>,
    /// Whether any tile holds a wonder that multiplies a trade route's district
    /// Gold, and the tile grid's epoch it was read at. See
    /// `Game::route_gold_wonder_stands`.
    route_gold_wonders: std::cell::Cell<Option<(u64, bool)>>,
    /// Each trade route's straight walk (`Game::route_walk`), by its two
    /// ends, and the tile grid's epoch every kept walk was taken at.
    route_walks: std::cell::RefCell<(u64, RouteWalks)>,
    /// The cities each city's Trade Routes reach (`Game::trade_route_reaches`).
    trade_reaches: std::cell::RefCell<trade_routes::TradeReaches>,
    /// The attack-envelope key's fold over the units (every unit but one
    /// owner's, or every unit), and the units' version it was taken at. See
    /// `Game::units_fold_kept`.
    units_fold: std::cell::Cell<Option<(u64, Option<usize>, u64)>>,
    keeps_rival_yields: std::cell::Cell<bool>,
    // How many citizen plans and luxury splits were answered from what was
    // kept. See `Game::kept_plans_reused`.
    kept_plans_reused: std::cell::Cell<u64>,
    kept_luxuries_reused: std::cell::Cell<u64>,
    // The acting seat's own cities as well; see `Game::keep_own_yields`.
    keeps_own_yields: std::cell::Cell<bool>,
    // `Game::apply` calls in flight. The rules read yields while they are
    // half-way through changing the board, so nothing is kept or reused
    // inside an action.
    acting: std::cell::Cell<u32>,
    // The instrument: derive every reused answer again and compare.
    audits_rival_yields: std::cell::Cell<bool>,
    auditing_rival_yields: std::cell::Cell<bool>,
    rival_yields_reused: std::cell::Cell<u64>,
    rival_yields_derived: std::cell::Cell<u64>,
    // What a read-only sweep asked one seat's policy deck, while a
    // `Game::trace_policy_reads` guard is alive. Nothing records unless a
    // caller opens a trace, so the ordinary path pays one predicted `Cell`
    // load per policy question and nothing else. It lives here rather than on
    // `Game` for the same two reasons the rest of this struct does: it is
    // derived, and a clone must start empty.
    policy_reads_on: std::cell::Cell<bool>,
    policy_reads: std::cell::RefCell<PolicyReadSet>,
    /// Flat grid-indexed lookup for [`Game::observed_settlement_loyalty`],
    /// keyed by weak `Arc` identity and plot count so speculative clones share
    /// the index while replacements and length edits invalidate automatically.
    settlement_loyalty_index:
        std::cell::RefCell<Option<Arc<native_settlement_loyalty::SettlementLoyaltyIndex>>>,
    /// Bitset marking tile indices adjacent to any feature with `adjacent_yields`
    /// or any `nazca_line` improvement, keyed by `(epoch, write_chain, tile_count, rules)`.
    adj_yield_neighbors: std::cell::RefCell<Option<Arc<city::AdjYieldNeighborMask>>>,
    /// Per-owner cached city `(science, culture)` rates for authoritative
    /// `player_decision_view_inner` readbacks, kept across turns while nothing
    /// affecting that owner's cities has changed. Starts empty on clone.
    pub(in crate::game) public_city_rates: std::cell::RefCell<player_view::PublicCityRatesCache>,
    /// Per-owner epoch-validated full city-state unique bonus mask for
    /// `city_yield_cs_bonus_mask`.
    yields_cs_bonus_masks: std::cell::RefCell<Vec<YieldsCsBonusMaskEntry>>,
    /// Cached `(tiles_state_id, max_fallout_until)` for `map_max_fallout_until`
    /// so repeated reads avoid TLS lock traffic.
    yields_max_fallout: std::cell::Cell<(u64, u32)>,
    /// Epoch-validated minor city-state suzerain fold for `envelope_belligerence_fingerprint`:
    /// `(players_epoch_beyond_sight, cities_location_stamp, turn, fold)`.
    minor_suzerain_fold: std::cell::Cell<Option<(u64, u64, u32, u64)>>,
}

/// What one read-only sweep asked a seat's policy deck — see
/// [`Game::trace_policy_reads`].
///
/// Every route from a slotted card to an answer runs through
/// [`Game::policy_effect`], [`Game::policy_effect_for_unit`] or
/// [`Game::has_policy`]; outside those three the deck is touched only by the
/// mutators that seat and drop cards, and by [`Game::modifier_context`], whose
/// callers are gated below. So a card naming none of the effect keys and none
/// of the card names recorded here cannot move a single number the sweep
/// produced: every lookup returns the value it already returned, the two runs
/// stay in lockstep, and the result is bit-for-bit the same `f64`.
/// Ordered-free set of interned policy effect keys recorded during a
/// [`Game::trace_policy_reads`] sweep. Exposes `.contains(&str)`,
/// `.is_empty()`, set equality, and `&PolicyEffectReadSet` iteration so
/// existing callers and tests keep working without `BTreeSet<String>` heap
/// allocations or `memcmp` probes.
#[derive(Clone, Debug, Default)]
pub(crate) struct PolicyEffectReadSet(Vec<Name>);

impl PolicyEffectReadSet {
    #[cfg(test)]
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[cfg(test)]
    #[inline]
    pub(crate) fn contains(&self, key: &str) -> bool {
        let bytes = key.as_bytes();
        self.0
            .iter()
            .any(|name| crate::specmap::same_bytes(name.as_str().as_bytes(), bytes))
    }

    #[inline]
    pub(crate) fn contains_name(&self, name: Name) -> bool {
        self.0.contains(&name)
    }

    #[inline]
    pub(crate) fn push(&mut self, name: Name) {
        self.0.push(name);
    }
}

impl PartialEq for PolicyEffectReadSet {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().all(|name| other.0.contains(name))
    }
}

impl Eq for PolicyEffectReadSet {}

impl<'a> IntoIterator for &'a PolicyEffectReadSet {
    type Item = &'a Name;
    type IntoIter = std::slice::Iter<'a, Name>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Set of interned policy card names recorded during [`Game::has_policy`].
#[derive(Clone, Debug, Default)]
pub(crate) struct PolicyCardReadSet(Vec<Name>);

impl PolicyCardReadSet {
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[inline]
    pub(crate) fn iter(&self) -> std::slice::Iter<'_, Name> {
        self.0.iter()
    }

    #[inline]
    pub(crate) fn contains(&self, card: &Name) -> bool {
        self.0.contains(card)
    }

    #[inline]
    pub(crate) fn push(&mut self, card: Name) {
        self.0.push(card);
    }
}

impl PartialEq for PolicyCardReadSet {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().all(|card| other.0.contains(card))
    }
}

impl Eq for PolicyCardReadSet {}

#[derive(Clone, Debug, Default)]
pub struct PolicyReadSet {
    /// Effect keys the sweep asked for, restricted to keys some card in the
    /// ruleset grants — a key no card grants cannot be a card's key.
    effects: PolicyEffectReadSet,
    /// Fast O(1) dedup bitset keyed by `rules.effect_index.policies` dense slot
    /// for the first 256 indexed policy effects (overflows fall back to `effects.contains_name`).
    effect_slot_bits: [u64; 4],
    /// Cards the sweep named to [`Game::has_policy`].
    cards: PolicyCardReadSet,
    /// A runtime modifier attachment of the traced seat requires a card. Those
    /// are matched against the whole deck by name in
    /// [`crate::rules::ModifierRequirements`] rather than by effect key, so a
    /// trace taken on such a seat can rule nothing inert.
    opaque: bool,
}

impl PolicyReadSet {
    /// Whether slotting or unslotting `card` is guaranteed to leave every
    /// number the traced sweep produced bit-for-bit identical.
    ///
    /// Conservative in one direction only. An unknown card, an effect key the
    /// sweep did ask for, or an attachment that requires a card all answer `false`,
    /// which costs the caller exactly the sweep it would have run anyway.
    pub fn card_is_inert(&self, rules: &Rules, card: Name) -> bool {
        if self.opaque || self.cards.contains(&card) {
            return false;
        }
        match rules.policies.get_interned(card) {
            Some(spec) => !spec
                .effects
                .iter_named()
                .any(|(key, _)| self.effects.contains_name(key)),
            None => false,
        }
    }

    /// Whether this trace can rule anything inert at all.
    pub fn is_opaque(&self) -> bool {
        self.opaque
    }

    pub(crate) fn effects(&self) -> &PolicyEffectReadSet {
        &self.effects
    }

    pub(crate) fn cards(&self) -> &PolicyCardReadSet {
        &self.cards
    }
}

/// Records what the sweep running under it asks the policy deck. Recording
/// stops when the guard is dropped, whether or not the caller took the answer.
pub struct PolicyReadTrace<'a> {
    game: &'a Game,
}

impl PolicyReadTrace<'_> {
    /// Stop recording and take what was recorded.
    pub fn finish(&self) -> PolicyReadSet {
        self.game.query_memo.policy_reads_on.set(false);
        std::mem::take(&mut *self.game.query_memo.policy_reads.borrow_mut())
    }
}

impl Drop for PolicyReadTrace<'_> {
    fn drop(&mut self) {
        self.game.query_memo.policy_reads_on.set(false);
        *self.game.query_memo.policy_reads.borrow_mut() = PolicyReadSet::default();
    }
}

/// What one side of [`Game::keep_rival_yields`] holds: the yields, and two
/// things every yield is derived from that other callers ask for by
/// themselves.
///
/// ★★★ THE YIELD WAS KEPT AND WHAT IT WAS MADE OF WAS THROWN AWAY. A city's
/// yields are its citizen plan summed, and the plan reads the city's
/// amenities, which read how the *empire's* luxuries are split between all
/// its cities. Keeping only the yield left every other reader of those two
/// paying in full: the Builder census, the worked-tile test and the state
/// document each ask for the plan and never the yield, and a city whose yield
/// had to be derived again re-split its whole empire's luxuries to learn one
/// city's share, once per city, wherever the caller held no query scope
/// across the cities. On the site's world the plan was 20% of the stepping
/// thread and the luxury split 4.8% (`docs/SIMULATOR_PERFORMANCE.md`,
/// 2026-11-11).
///
/// Nothing new decides when these are dropped. They live in the same two
/// maps as the yields, are filled and read under the same conditions
/// (`Game::kept_derivations_for`), and every `clear` that drops a yield drops
/// them with it. That is the whole of the argument that they are exact: a
/// plan and a split are functions of board state the yield already reads, so
/// whatever must drop the yield is all that can change them.
#[derive(Clone, Default)]
pub(crate) struct KeptDerivations {
    pub(crate) yields: BTreeMap<u32, Yields>,
    /// By city: the unweighted citizen plan.
    pub(crate) plans: BTreeMap<u32, CitizenPlan>,
    /// By player: the luxury amenities allotted to each of its cities.
    pub(crate) luxuries: BTreeMap<usize, BTreeMap<u32, i64>>,
    /// By city: the full housing breakdown (`city_housing_sources`).
    pub(crate) housing: BTreeMap<u32, HousingSources>,
    /// By city: local amenities before empire luxury allocation (`city_local_amenities`).
    pub(crate) local_amenities: BTreeMap<u32, i64>,
    /// By player: distinct connected/traded luxury names (`empire_luxury_names`).
    pub(crate) luxury_names: BTreeMap<usize, Arc<BTreeSet<Name>>>,
    /// By city: yields of active built districts (`district_yields`).
    pub(crate) district_yields: BTreeMap<u32, Vec<(Name, Pos, Yields)>>,
}

impl KeptDerivations {
    pub(crate) fn clear(&mut self) {
        self.yields.clear();
        self.plans.clear();
        self.luxuries.clear();
        self.housing.clear();
        self.local_amenities.clear();
        self.luxury_names.clear();
        self.district_yields.clear();
    }
}

/// How far an action reaches into the yields `Game::keep_rival_yields` holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionReach {
    /// Only the acting seat's own cities can read differently afterwards.
    OwnCities,
    /// Anything can.
    Board,
    /// Only the acting unit was written, or nothing was: nothing kept is
    /// dropped. See the ordinary-move and refused-card notes in `Game::apply`.
    UnitOnly,
    /// Only one of the acting seat's own cities was written, and only what
    /// it builds: that city's kept answers are dropped and its seat's luxury
    /// split, nothing else. See the `Produce` note in `Game::apply`.
    OwnCity(u32),
}

impl QueryCache {
    /// Make the kept maps answer for the board at tile `epoch`.
    ///
    /// Setting `rival_yields_epoch` is what lets an entry answer, so whatever
    /// the maps hold from another epoch goes first. A view that copied one
    /// city's kept answers in and then set the epoch also blessed every other
    /// answer the maps still held from turns before: a luxury set that
    /// predates a new Quarry answered two turns later (seed 96500006, Fjords).
    pub(in crate::game) fn kept_answer_for_epoch(&self, epoch: u64) {
        if self.rival_yields_epoch.get() != epoch {
            self.rival_yields.borrow_mut().clear();
            self.own_yields.borrow_mut().clear();
            self.rival_yields_epoch.set(epoch);
        }
    }

    /// An action is about to change the board. Nothing kept before it may
    /// answer for the board after it.
    fn action_begins(&self, reach: ActionReach) {
        self.acting.set(self.acting.get() + 1);
        self.drop_kept_yields(reach);
    }

    /// The action is over, successful or not. Whatever the rules derived
    /// while it was half-applied goes too.
    fn action_ends(&self, reach: ActionReach) {
        self.acting.set(self.acting.get().saturating_sub(1));
        self.drop_kept_yields(reach);
    }

    fn drop_kept_yields(&self, reach: ActionReach) {
        if !self.keeps_rival_yields.get() || reach == ActionReach::UnitOnly {
            return;
        }
        if let ActionReach::OwnCity(cid) = reach {
            let mut own = self.own_yields.borrow_mut();
            own.yields.remove(&cid);
            own.plans.remove(&cid);
            own.housing.remove(&cid);
            own.local_amenities.remove(&cid);
            own.district_yields.remove(&cid);
            own.luxuries.clear();
            own.luxury_names.clear();
            return;
        }
        self.own_yields.borrow_mut().clear();
        if reach == ActionReach::Board {
            self.rival_yields.borrow_mut().clear();
        }
    }

    /// Finish an own-city local tile action (`Improve`, `RepairImprovement`,
    /// `BuyPlot`, `BuildRailroad`) after proving every written tile leaves
    /// every other player's city yields untouched: drop `own_yields` and
    /// advance `rival_yields_epoch` from `epoch_before` to `map_epoch`.
    fn finish_local_tile_action(&self, epoch_before: u64, map_epoch: u64) {
        self.acting.set(self.acting.get().saturating_sub(1));
        if !self.keeps_rival_yields.get() {
            return;
        }
        self.own_yields.borrow_mut().clear();
        if self.rival_yields_epoch.get() == epoch_before {
            self.rival_yields_epoch.set(map_epoch);
        } else if self.rival_yields_epoch.get() != map_epoch {
            self.rival_yields.borrow_mut().clear();
            self.rival_yields_epoch.set(map_epoch);
        }
    }

    /// Finish a non-wrapping `Action::EndTurn` when nothing visible to other
    /// seats' city yields changed during `begin_turn(next)`: drop `next`'s
    /// cities (just ticked), promote `ending`'s still-valid `own_yields` into
    /// `rival_yields`, and keep every untouched rival's derivations warm.
    fn finish_end_turn_transition(
        &self,
        next: usize,
        cities: &city_roster::Cities,
        ending_own_stamp: u64,
        epoch_before: u64,
        map_epoch: u64,
    ) {
        self.acting.set(self.acting.get().saturating_sub(1));
        if !self.keeps_rival_yields.get() {
            return;
        }
        if self.rival_yields_epoch.get() != epoch_before {
            self.own_yields.borrow_mut().clear();
            self.rival_yields.borrow_mut().clear();
            self.rival_yields_epoch.set(map_epoch);
            return;
        }
        if map_epoch != epoch_before {
            self.rival_yields_epoch.set(map_epoch);
        }
        let mut rival = self.rival_yields.borrow_mut();
        rival
            .yields
            .retain(|cid, _| cities.owner_of(*cid).is_some_and(|owner| owner != next));
        rival
            .plans
            .retain(|cid, _| cities.owner_of(*cid).is_some_and(|owner| owner != next));
        rival
            .housing
            .retain(|cid, _| cities.owner_of(*cid).is_some_and(|owner| owner != next));
        rival
            .local_amenities
            .retain(|cid, _| cities.owner_of(*cid).is_some_and(|owner| owner != next));
        rival
            .district_yields
            .retain(|cid, _| cities.owner_of(*cid).is_some_and(|owner| owner != next));
        rival.luxuries.remove(&next);
        rival.luxury_names.remove(&next);
        let mut own = self.own_yields.borrow_mut();
        if self.keeps_own_yields.get() && self.own_yields_stamp.get() == ending_own_stamp {
            while let Some((cid, ys)) = own.yields.pop_first() {
                rival.yields.insert(cid, ys);
            }
            while let Some((cid, plan)) = own.plans.pop_first() {
                rival.plans.insert(cid, plan);
            }
            while let Some((cid, housing)) = own.housing.pop_first() {
                rival.housing.insert(cid, housing);
            }
            while let Some((cid, local)) = own.local_amenities.pop_first() {
                rival.local_amenities.insert(cid, local);
            }
            while let Some((cid, dists)) = own.district_yields.pop_first() {
                rival.district_yields.insert(cid, dists);
            }
            while let Some((owner, split)) = own.luxuries.pop_first() {
                rival.luxuries.insert(owner, split);
            }
            while let Some((owner, names)) = own.luxury_names.pop_first() {
                rival.luxury_names.insert(owner, names);
            }
        }
        own.clear();
    }
}

impl Clone for QueryCache {
    /// A clone starts with no open `QueryMemo` maps, while inheriting
    /// epoch-validated read-only caches (using cheap `Arc`/bit copies) so
    /// speculative lookahead clones do not rebuild `PlayerFastEntry`,
    /// suzerain tables, air patrols, or territory access from scratch.
    fn clone(&self) -> Self {
        Self {
            city_state_names_stable: std::cell::Cell::new(self.city_state_names_stable.get()),
            player_fast: std::cell::RefCell::new(self.player_fast.borrow().clone()),
            air_patrols_stable: std::cell::RefCell::new(self.air_patrols_stable.borrow().clone()),
            suzerain_stable: std::cell::RefCell::new(self.suzerain_stable.borrow().clone()),
            unit_territory_access_stable: std::cell::RefCell::new(
                self.unit_territory_access_stable.borrow().clone(),
            ),
            route_gold_wonders: std::cell::Cell::new(self.route_gold_wonders.get()),
            units_fold: std::cell::Cell::new(self.units_fold.get()),
            settlement_loyalty_index: std::cell::RefCell::new(
                self.settlement_loyalty_index.borrow().clone(),
            ),
            adj_yield_neighbors: std::cell::RefCell::new(self.adj_yield_neighbors.borrow().clone()),
            minor_suzerain_fold: std::cell::Cell::new(self.minor_suzerain_fold.get()),
            ..QueryCache::default()
        }
    }
}

/// Scope over which `Game::city_yields`, `Game::traversal_class`, and the
/// empire-wide read aggregates answer from a cache. Dropping the outermost
/// guard clears it.
/// Every unit flying a patrol, as `(owner, tile)` — see `Game::air_patrols`.
type AirPatrols = Arc<Vec<(usize, Pos)>>;

#[derive(Clone, Copy)]
struct YieldsCsBonusMaskEntry {
    players_epoch: u64,
    cities_loc_stamp: u64,
    turn: u32,
    mask: u16,
}

impl YieldsCsBonusMaskEntry {
    const EMPTY: Self = Self {
        players_epoch: 0,
        cities_loc_stamp: 0,
        turn: u32::MAX,
        mask: 0,
    };
}

/// `true` at `Name::id` for improvements that grant passage — see
/// `Game::passage_improvements`.
type PassageTable = Arc<Vec<bool>>;
/// Per-`(pid, water)` pre-filtered builder improvements — see
/// `Game::builder_improvement_candidates`.
type BuilderCandidatesByPlayer = crate::fast_map::FastMap<(usize, bool), Arc<Vec<(Name, usize)>>>;

/// What a movement flood asks about one unit and gets the same answer for at
/// every tile it considers — see [`Game::step_terms`], [`Game::move_terms`]
/// and [`Game::naval_move_terms`].
///
/// The three groups are filled independently, because the code they come from
/// asks for them independently: a step cost never needs the support aura, and
/// a land unit standing on land never needs the naval unlocks. Deriving a
/// group its caller did not ask for would charge a one-off caller for work the
/// open-coded version skipped, which is how a memo becomes a pessimization.
///
/// Each field is the *value* the open-coded expression produced, not a
/// simplification of it, so the arithmetic that reads them adds the same terms
/// in the same order and lands on the same bits.
#[derive(Clone, Copy, Default)]
struct MovementProfile {
    step: Option<StepTerms>,
    moves: Option<MoveTerms>,
    naval: Option<NavalMoveTerms>,
}

/// The unit's half of `Game::unit_step_cost`.
#[derive(Clone, Copy)]
struct StepTerms {
    /// A religious unit whose religion flattens every step to 1 MP.
    religious_flat_movement: bool,
    /// Inherent movement from the unit rules, not a promotion or road.
    ignores_terrain_movement_cost: bool,
    ignores_river_movement_cost: bool,
    /// `unit_effect(unit, "woods_move_cost")`.
    woods_move_cost: f64,
    /// `unit_effect(unit, "hills_move_cost")`.
    hills_move_cost: f64,
    /// `promotion_effect(unit, crate::name!("amphibious"))`.
    amphibious: f64,
    /// `unit_ignores_shores(unit)`, for a unit that embarks.
    ignores_shores: bool,
}

/// The terms of `Game::unit_base_max_moves_at` that do not read the tile.
#[derive(Clone, Copy)]
struct MoveTerms {
    /// `promotion_effect(unit, crate::name!("movement"))`.
    promotion_movement: f64,
    civilization_movement: f64,
    /// A religious unit standing beside a Guru of its own religion. The wonder
    /// effect that pays for it stays at the call site: it is this seven-tile
    /// occupancy scan, not the lookup, that costs anything.
    guru_adjacent: bool,
    /// Monumentality is active and this unit is a Builder.
    ///
    /// Firaxis's `COMMEMORATION_INFRASTRUCTURE_GA_MOVEMENT` modifier is
    /// gated by `REQUIREMENT_UNIT_IS_BUILDER`; Settlers receive the faith
    /// purchase discount, but not the two movement points. Keeping those
    /// effects separate matters to the live mirror: a Settler with the
    /// fictional four-point allowance can be judged unable to cross a river
    /// even though the host correctly lets its real two-point unit cross.
    monumentality_builder: bool,
    /// Exodus of the Evangelists is active and this unit is religious.
    exodus_religious: bool,
    /// `adjacent_support_effect(unit, "adjacent_movement")`.
    adjacent_movement: f64,
}

/// The movement unlocks only a naval or embarked unit is charged for.
#[derive(Clone, Copy)]
struct NavalMoveTerms {
    /// `tree_effect(unit.owner, "naval_movement")`.
    naval_movement_tree: f64,
    /// `tree_effect(unit.owner, "embarked_movement")`.
    embarked_movement_tree: f64,
    /// 2 more embarked: the Maori's units and Phoenicia's Settlers.
    embarks_faster: bool,
    /// `empire_wonder_effect(unit.owner, crate::name!("naval_movement"))`.
    naval_movement_wonder: f64,
    /// Hic Sunt Dracones in a Golden or Heroic Age.
    exploration_age: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TerritoryAccessStamp {
    players_epoch: u64,
    cities_gen: u64,
    turn: u32,
    n_players: usize,
    deals_sig: u64,
    rules_ptr: usize,
}

#[derive(Clone)]
struct TerritoryAccessStable {
    stamp: TerritoryAccessStamp,
    by_mover: Vec<Option<(u64, Arc<Vec<bool>>)>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum QueryMemoKind {
    Full,
    Movement,
    CityYields,
}

pub struct QueryMemo<'a> {
    game: &'a Game,
    outermost: bool,
    kind: QueryMemoKind,
}

impl QueryMemo<'_> {
    #[inline]
    pub(crate) fn is_outermost(&self) -> bool {
        self.outermost
    }
}

/// Strictly policy-independent `QueryCache` maps shared (moved in/out without
/// cloning) across candidate policy counterfactuals on an otherwise immutable
/// board. Every field here has zero dependency on any player's policy deck.
#[derive(Default)]
pub(crate) struct PolicyMemoReusable {
    appeal: crate::fast_map::FastMap<Pos, i32>,
    lux_names: crate::fast_map::FastMap<usize, BTreeSet<Name>>,
    national_parks: NationalParksByPlayer,
    regional_slots: RegionalSlotsByPlayer,
    wonder_effects: WonderEffectsByPlayer,
    tree_effects: crate::fast_map::FastMap<(usize, u32), f64>,
}

/// `shared_reads`-guarded `QueryCache` maps captured right after the
/// empire-shared pre-warm in `ReadingParts::build`. Cloned into a candidate's
/// `QueryMemo` only when `shared_inert == true` (proving the candidate card
/// cannot alter any entry recorded here).
#[derive(Clone, Default)]
pub(crate) struct PolicyMemoShared {
    lux_alloc: crate::fast_map::FastMap<usize, BTreeMap<u32, i64>>,
    powered: crate::fast_map::FastMap<u32, bool>,
    regional: crate::fast_map::FastMap<u32, (Yields, f64)>,
    amenities: crate::fast_map::FastMap<u32, i64>,
}

pub(crate) struct PolicyMemoReusableGuard<'a> {
    game: &'a Game,
    reusable: &'a mut PolicyMemoReusable,
    active: bool,
}

impl Drop for PolicyMemoReusableGuard<'_> {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        let memo = &self.game.query_memo;
        if let Some(map) = memo.appeal.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.reusable.appeal);
        }
        if let Some(map) = memo.lux_names.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.reusable.lux_names);
        }
        if let Some(map) = memo.national_parks.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.reusable.national_parks);
        }
        if let Some(map) = memo.regional_slots.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.reusable.regional_slots);
        }
        if let Some(map) = memo.wonder_effects.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.reusable.wonder_effects);
        }
        if let Some(map) = memo.tree_effects.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.reusable.tree_effects);
        }
    }
}

#[derive(Default)]
struct QueryMemoSpares {
    populated_mask: u32,
    yields: crate::fast_map::FastMap<u32, Yields>,
    appeal: crate::fast_map::FastMap<Pos, i32>,
    tile_yields: crate::fast_map::FastMap<Pos, Yields>,
    district_yields: crate::fast_map::FastMap<(Name, Pos), Yields>,
    traversal: crate::fast_map::FastMap<u32, Option<TraversalClass>>,
    movement: crate::fast_map::FastMap<u32, MovementProfile>,
    amenities: crate::fast_map::FastMap<u32, i64>,
    housing: crate::fast_map::FastMap<u32, HousingSources>,
    unit_territory_access: TerritoryAccessByClass,
    lux_alloc: crate::fast_map::FastMap<usize, BTreeMap<u32, i64>>,
    lux_names: crate::fast_map::FastMap<usize, BTreeSet<Name>>,
    suzerain: crate::fast_map::FastMap<usize, Option<usize>>,
    regional: crate::fast_map::FastMap<u32, (Yields, f64)>,
    tree_effects: crate::fast_map::FastMap<(usize, u32), f64>,
    builder_candidates: BuilderCandidatesByPlayer,
    purchase_price: PurchasePriceMemo,
    worked_backlog: crate::fast_map::FastMap<usize, usize>,
    production_backlog: crate::fast_map::FastMap<usize, (usize, usize)>,
    housed_works: HousedWorksByPlayer,
    housed_pieces: HousedPiecesByPlayer,
    gw_slots: GreatWorkSlotsByPlayer,
    gw_housing: GreatWorkHousing,
    powered: crate::fast_map::FastMap<u32, bool>,
    national_parks: NationalParksByPlayer,
    regional_slots: RegionalSlotsByPlayer,
    wonder_effects: WonderEffectsByPlayer,
    tourism: crate::fast_map::FastMap<usize, (f64, f64)>,
    domestic_tourists: crate::fast_map::FastMap<usize, i64>,
}

thread_local! {
    static QUERY_MEMO_SPARES: std::cell::RefCell<QueryMemoSpares> =
        std::cell::RefCell::new(QueryMemoSpares::default());
}

const QUERY_MEMO_SPARE_MAX_CAP: usize = 256;

#[inline]
pub(in crate::game) fn take_query_spare<K, V>(
    spare: &mut crate::fast_map::FastMap<K, V>,
    mask: &mut u32,
    bit: u32,
) -> Option<crate::fast_map::FastMap<K, V>> {
    if (*mask & (1u32 << bit)) != 0 {
        *mask &= !(1u32 << bit);
        Some(std::mem::take(spare))
    } else {
        Some(crate::fast_map::FastMap::default())
    }
}

#[inline]
fn recycle_query_map<K, V>(
    slot: &std::cell::RefCell<Option<crate::fast_map::FastMap<K, V>>>,
    spare: &mut crate::fast_map::FastMap<K, V>,
    mask: &mut u32,
    bit: u32,
) {
    if let Some(mut map) = slot.borrow_mut().take() {
        let cap = map.capacity();
        if cap > 0 && cap <= QUERY_MEMO_SPARE_MAX_CAP {
            if !map.is_empty() {
                map.clear();
            }
            *spare = map;
            *mask |= 1u32 << bit;
        }
    }
}

impl QueryMemo<'_> {
    #[inline(never)]
    fn drop_outermost(&mut self) {
        let q = &self.game.query_memo;
        if self.kind == QueryMemoKind::Movement {
            q.memo_active
                .set(q.memo_active.get() & !MEMO_ACTIVE_MOVEMENT);
            QUERY_MEMO_SPARES.with(|cell| {
                let mut spares = cell.borrow_mut();
                let s = &mut *spares;
                recycle_query_map(&q.traversal, &mut s.traversal, &mut s.populated_mask, 4);
                recycle_query_map(&q.movement, &mut s.movement, &mut s.populated_mask, 5);
                recycle_query_map(
                    &q.unit_territory_access,
                    &mut s.unit_territory_access,
                    &mut s.populated_mask,
                    8,
                );
                recycle_query_map(&q.suzerain, &mut s.suzerain, &mut s.populated_mask, 11);
                recycle_query_map(
                    &q.tree_effects,
                    &mut s.tree_effects,
                    &mut s.populated_mask,
                    13,
                );
            });
            q.war_mask_last.set(None);
            return;
        }
        if self.kind == QueryMemoKind::CityYields {
            q.memo_active.set(q.memo_active.get() & !MEMO_ACTIVE_YIELDS);
            QUERY_MEMO_SPARES.with(|cell| {
                let mut spares = cell.borrow_mut();
                let s = &mut *spares;
                recycle_query_map(&q.yields, &mut s.yields, &mut s.populated_mask, 0);
                recycle_query_map(&q.appeal, &mut s.appeal, &mut s.populated_mask, 1);
                recycle_query_map(
                    &q.district_yields,
                    &mut s.district_yields,
                    &mut s.populated_mask,
                    3,
                );
                recycle_query_map(&q.amenities, &mut s.amenities, &mut s.populated_mask, 6);
                recycle_query_map(&q.housing, &mut s.housing, &mut s.populated_mask, 7);
                recycle_query_map(&q.lux_alloc, &mut s.lux_alloc, &mut s.populated_mask, 9);
                recycle_query_map(&q.lux_names, &mut s.lux_names, &mut s.populated_mask, 10);
                recycle_query_map(&q.suzerain, &mut s.suzerain, &mut s.populated_mask, 11);
                recycle_query_map(&q.regional, &mut s.regional, &mut s.populated_mask, 12);
                recycle_query_map(
                    &q.tree_effects,
                    &mut s.tree_effects,
                    &mut s.populated_mask,
                    13,
                );
                recycle_query_map(
                    &q.housed_works,
                    &mut s.housed_works,
                    &mut s.populated_mask,
                    18,
                );
                recycle_query_map(
                    &q.housed_pieces,
                    &mut s.housed_pieces,
                    &mut s.populated_mask,
                    19,
                );
                recycle_query_map(&q.gw_slots, &mut s.gw_slots, &mut s.populated_mask, 20);
                recycle_query_map(&q.gw_housing, &mut s.gw_housing, &mut s.populated_mask, 21);
                recycle_query_map(&q.powered, &mut s.powered, &mut s.populated_mask, 22);
                recycle_query_map(
                    &q.national_parks,
                    &mut s.national_parks,
                    &mut s.populated_mask,
                    23,
                );
                recycle_query_map(
                    &q.regional_slots,
                    &mut s.regional_slots,
                    &mut s.populated_mask,
                    24,
                );
                recycle_query_map(
                    &q.wonder_effects,
                    &mut s.wonder_effects,
                    &mut s.populated_mask,
                    25,
                );
            });
            q.alternate_production.set(None);
            q.city_state_names.set(None);
            q.war_mask_last.set(None);
            return;
        }
        q.memo_active.set(0);
        QUERY_MEMO_SPARES.with(|cell| {
            let mut spares = cell.borrow_mut();
            let s = &mut *spares;
            recycle_query_map(&q.yields, &mut s.yields, &mut s.populated_mask, 0);
            recycle_query_map(&q.appeal, &mut s.appeal, &mut s.populated_mask, 1);
            recycle_query_map(&q.tile_yields, &mut s.tile_yields, &mut s.populated_mask, 2);
            recycle_query_map(
                &q.district_yields,
                &mut s.district_yields,
                &mut s.populated_mask,
                3,
            );
            recycle_query_map(&q.traversal, &mut s.traversal, &mut s.populated_mask, 4);
            recycle_query_map(&q.movement, &mut s.movement, &mut s.populated_mask, 5);
            recycle_query_map(&q.amenities, &mut s.amenities, &mut s.populated_mask, 6);
            recycle_query_map(&q.housing, &mut s.housing, &mut s.populated_mask, 7);
            recycle_query_map(
                &q.unit_territory_access,
                &mut s.unit_territory_access,
                &mut s.populated_mask,
                8,
            );
            recycle_query_map(&q.lux_alloc, &mut s.lux_alloc, &mut s.populated_mask, 9);
            recycle_query_map(&q.lux_names, &mut s.lux_names, &mut s.populated_mask, 10);
            recycle_query_map(&q.suzerain, &mut s.suzerain, &mut s.populated_mask, 11);
            recycle_query_map(&q.regional, &mut s.regional, &mut s.populated_mask, 12);
            recycle_query_map(
                &q.tree_effects,
                &mut s.tree_effects,
                &mut s.populated_mask,
                13,
            );
            recycle_query_map(
                &q.builder_candidates,
                &mut s.builder_candidates,
                &mut s.populated_mask,
                14,
            );
            recycle_query_map(
                &q.purchase_price,
                &mut s.purchase_price,
                &mut s.populated_mask,
                15,
            );
            recycle_query_map(
                &q.worked_backlog,
                &mut s.worked_backlog,
                &mut s.populated_mask,
                16,
            );
            recycle_query_map(
                &q.production_backlog,
                &mut s.production_backlog,
                &mut s.populated_mask,
                17,
            );
            recycle_query_map(
                &q.housed_works,
                &mut s.housed_works,
                &mut s.populated_mask,
                18,
            );
            recycle_query_map(
                &q.housed_pieces,
                &mut s.housed_pieces,
                &mut s.populated_mask,
                19,
            );
            recycle_query_map(&q.gw_slots, &mut s.gw_slots, &mut s.populated_mask, 20);
            recycle_query_map(&q.gw_housing, &mut s.gw_housing, &mut s.populated_mask, 21);
            recycle_query_map(&q.powered, &mut s.powered, &mut s.populated_mask, 22);
            recycle_query_map(
                &q.national_parks,
                &mut s.national_parks,
                &mut s.populated_mask,
                23,
            );
            recycle_query_map(
                &q.regional_slots,
                &mut s.regional_slots,
                &mut s.populated_mask,
                24,
            );
            recycle_query_map(
                &q.wonder_effects,
                &mut s.wonder_effects,
                &mut s.populated_mask,
                25,
            );
            recycle_query_map(&q.tourism, &mut s.tourism, &mut s.populated_mask, 26);
            recycle_query_map(
                &q.domestic_tourists,
                &mut s.domestic_tourists,
                &mut s.populated_mask,
                27,
            );
        });
        q.alternate_production.set(None);
        *q.air_patrols.borrow_mut() = None;
        *q.passage_improvements.borrow_mut() = None;
        q.city_state_names.set(None);
        q.war_mask_last.set(None);
    }
}

impl Drop for QueryMemo<'_> {
    #[inline]
    fn drop(&mut self) {
        if self.outermost {
            self.drop_outermost();
        }
    }
}

impl VisionCache {
    fn reset(&mut self, stamp: u64) {
        self.stamp = stamp;
        self.entries = Arc::new(VisionCacheEntries::default());
        self.rays_at = RaysAt::default();
        self.unit_unions.clear();
    }

    #[inline]
    fn unit_union(
        &self,
        stamp: u64,
        pid: usize,
        tiles_len: usize,
        owner_epoch: u64,
    ) -> Option<&SharedSight> {
        if self.stamp != stamp {
            return None;
        }
        self.unit_unions
            .get(pid)
            .and_then(|slot| slot.as_ref())
            .filter(|(len, ep, _)| *len == tiles_len && *ep == owner_epoch)
            .map(|(_, _, seen)| seen)
    }

    #[inline]
    fn clear_unit_union(&mut self, pid: usize) {
        if let Some(slot) = self.unit_unions.get_mut(pid) {
            *slot = None;
        }
    }

    #[inline]
    fn put_unit_union(
        &mut self,
        stamp: u64,
        pid: usize,
        tiles_len: usize,
        owner_epoch: u64,
        seen: SharedSight,
    ) {
        if self.stamp != stamp {
            self.reset(stamp);
        }
        if self.unit_unions.len() <= pid {
            self.unit_unions.resize_with(pid + 1, || None);
        }
        self.unit_unions[pid] = Some((tiles_len, owner_epoch, seen));
    }

    /// The geometry the kept rays were cast under, when it is known.
    fn ray_geometry(&self) -> Option<SightGeometry> {
        self.rays_at.geometry.clone()
    }

    /// Move to `stamp`, whose parts are `geometry`, keeping the rays `keep`
    /// accepts; `None` keeps none, as [`Self::reset`] does. Each unit's own
    /// entry is dropped either way: a unit whose ray was kept finds it again
    /// in `rays_at`.
    fn rebase(&mut self, stamp: u64, geometry: SightGeometry, keep: Option<KeepRay<'_>>) {
        let rays = match keep {
            Some(keep) => {
                let mut rays = std::mem::take(&mut self.rays_at.rays);
                rays.retain(|at, _| keep(&at.origin, at.radius));
                rays
            }
            None => Default::default(),
        };
        self.reset(stamp);
        self.rays_at = RaysAt {
            rays,
            geometry: Some(geometry),
        };
    }

    /// At most this many rays are kept by position; the table is emptied
    /// when it is full. A ray is a few hundred bytes on a ladder map and a
    /// few kilobytes on the site's largest worlds, so a full table is a few
    /// megabytes at most. Rays now outlive a change of stamp
    /// ([`VisionCache::rebase`]), so the table fills where a reset used to
    /// empty it first: at 256 a 250-turn site game (seed 7) emptied it 298
    /// times.
    const RAYS_AT_CAP: usize = 1024;

    fn ray_at(&mut self, stamp: u64, at: &RayAt) -> Option<SharedSight> {
        if self.stamp != stamp {
            return None;
        }
        self.rays_at.rays.get(at).cloned()
    }

    fn put_ray_at(&mut self, stamp: u64, at: RayAt, seen: SharedSight) {
        if self.stamp != stamp {
            self.reset(stamp);
        }
        if self.rays_at.rays.len() >= Self::RAYS_AT_CAP {
            self.rays_at.rays.clear();
        }
        self.rays_at.rays.insert(at, seen);
    }

    fn wonders(&mut self, stamp: u64, build: impl FnOnce() -> BTreeSet<Name>) -> &BTreeSet<Name> {
        if self
            .built_wonders
            .as_ref()
            .is_none_or(|(built_at, _)| *built_at != stamp)
        {
            self.built_wonders = Some((stamp, build()));
        }
        &self.built_wonders.as_ref().expect("just built").1
    }

    fn lookup(&mut self, stamp: u64, uid: u32, key: u64) -> Option<&SharedSight> {
        if self.stamp != stamp {
            self.reset(stamp);
            return None;
        }
        self.entries
            .by_unit
            .get(&uid)
            .filter(|(k, _)| *k == key)
            .map(|(_, seen)| seen)
    }

    fn put_shared(&mut self, stamp: u64, uid: u32, key: u64, seen: SharedSight) {
        if self.stamp != stamp {
            self.reset(stamp);
        }
        Arc::make_mut(&mut self.entries)
            .by_unit
            .insert(uid, (key, seen));
    }

    /// Fold worker-local sight answers back into the authoritative cache.
    ///
    /// Every worker starts from a clone of the same final position. Ignore a
    /// cache that never advanced to that position's stamp (a seat with no
    /// sight sources can legitimately leave it untouched). An unchanged worker
    /// still points at the authoritative table, so it needs no merge at all;
    /// a worker that derived a missing ray has its own copy-on-write table,
    /// which is folded through `put_shared`.
    fn merge_current(&mut self, other: VisionCache, stamp: u64) {
        if other.stamp != stamp {
            return;
        }
        if self.stamp != stamp {
            self.reset(stamp);
        }
        if !Arc::ptr_eq(&self.entries, &other.entries) {
            let entries = Arc::make_mut(&mut self.entries);
            entries.by_unit.reserve(other.entries.by_unit.len());
            for (&unit, (key, seen)) in &other.entries.by_unit {
                entries.by_unit.insert(unit, (*key, seen.clone()));
            }
        }
        if let Some(wonders) = other.built_wonders {
            self.built_wonders = Some(wonders);
        }
    }
}

/// The expensive, viewer-independent part of one unit's attack envelope.
///
/// An AI still decides whether this unit is hostile and visible to its own
/// seat. Once those filters have selected a unit, though,
/// [`Game::attack_reach_from_flood`] reads only the board and that unit. Keep
/// the exact targets with the movement footprint used for invalidation.
/// The footprint includes stops imposed by zones of control. Its one-tile
/// border covers the steps that exhausted movement on terrain alone.
#[derive(Debug)]
pub(crate) struct AttackReachFromFlood {
    /// The target list is immutable once the flood has built it. Keeping it
    /// behind an `Arc` lets the AI's `EnvelopeReach` retain precisely this
    /// sorted list instead of allocating and copying a second one per
    /// envelope rebuild.
    targets: Arc<[Pos]>,
    flood: Vec<Pos>,
}

impl AttackReachFromFlood {
    #[inline]
    pub(crate) fn shared_targets(&self) -> Arc<[Pos]> {
        Arc::clone(&self.targets)
    }

    #[inline]
    pub(crate) fn flood(&self) -> &[Pos] {
        &self.flood
    }
}

/// Reach answers for one complete envelope-board fingerprint.
///
/// `BasicAi` already computes this fingerprint before it asks for an envelope.
/// Storing only one board at a time is deliberate: a speculative branch that
/// changes a unit must never be served its parent's reach, and retaining a
/// table for every short-lived tactical branch would trade flood work for an
/// unbounded cache. A matching board, however, is common when separate
/// controllers inspect the same position, and a game clone shares this cache
/// through its [`Arc`].
#[derive(Default)]
struct AttackReachCache {
    key: Option<(u32, u64)>,
    reaches: HashMap<u32, Arc<AttackReachFromFlood>>,
    #[cfg(test)]
    computations: u64,
}

/// Everything about a mover that decides which tiles it could ever stand
/// on, boiled down to four flags. Two units with equal classes traverse
/// exactly the same set of tiles, so one connectivity map computed for the
/// class serves every such unit. Per-edge and per-moment rules — cliffs,
/// stacking, closed borders, zone of control — are deliberately absent:
/// they gate individual steps, not which regions exist.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TraversalClass {
    /// Naval movement: water, city centers, and canal-like districts.
    sea: bool,
    /// A land mover that may enter water (embarkation, or a wading giant).
    embark: bool,
    /// May enter deep ocean (ocean navigation, or a wading giant).
    ocean: bool,
    /// A worker whose unlocked improvement lets it climb mountains.
    mountain: bool,
}

/// Connected regions of the map, one labeling per way of moving.
///
/// `zones[i]` labels tile `i` (in map order) with a region id, 0 for tiles
/// the class can never stand on. Two tiles with the same non-zero label are
/// linked by a chain of statically-traversable tiles, so the router can
/// reject a target on a foreign landmass in one lookup instead of flooding
/// the world to discover the disconnect. Labels over-approximate true
/// reachability — dynamic blockers like stacking, borders, and foreign
/// cities are ignored — which is the safe direction: a zone mismatch is
/// proof no route exists, while a match is still verified by the search.
///
/// Region maps are shared (`Arc`) so the AI's per-branch game clones copy a
/// pointer, not the world.
#[derive(Default)]
pub struct RoutingCache {
    stamp: u64,
    zones: Vec<(TraversalClass, std::sync::Arc<Vec<u32>>)>,
    /// Geographical land areas for city spacing, independent of unit movement.
    founding_areas: Option<(u64, Arc<city::founding_range::LandAreas>)>,
    paths: Vec<PlannedRoute>,
    /// Reverse distance fields shared by units with the same traversal and
    /// border access. A large goal set (unexplored tiles, landing sites, or a
    /// staging ring) is otherwise flooded once from every unit that asks for
    /// its nearest member. The field is derived state and is discarded on a
    /// map/turn epoch change or when a game is cloned for a branch.
    reverse_fields: Vec<ReverseFlowField>,
    /// Folded city ids and owners used by route access checks. City ownership
    /// changes invalidate routing paths, so compute this once per routing
    /// epoch instead of walking every city for every unit route query.
    city_owner_key: Option<u64>,
    /// Each class's labels with what they were drawn from, kept past the
    /// stamp that clears `zones`. See [`KeptZones`].
    kept: Vec<KeptZones>,
}

/// One traversal class's region labels, with the per-tile predicate they were
/// flooded from and what that predicate read.
///
/// ★★ THE WHOLE MAP, FOR ONE ROAD. The labels were thrown away with the
/// routing stamp, which moves on every tile write and every turn, and the
/// next route asked `class_can_traverse` of every tile again and re-flooded
/// the map: 1.7% of a gene-screen game, for writes that almost never change
/// whether a class can stand on a tile at all. The predicate reads the rules,
/// the tile, and whether a city stands on it (`Game::city_at`), and nothing
/// else. So the bits are kept by tile, and a later ask re-reads only the
/// tiles the grid's write log names since (`TileGrid::writes_since_state`) and the
/// tiles whose city changed; when no bit moves, the labels are the same
/// labels, and when one does, the flood runs again over the kept bits. When
/// the log cannot say, or the rules are another set, the map is read afresh.
#[derive(Clone)]
struct KeptZones {
    class: TraversalClass,
    rules: Arc<Rules>,
    /// The exact grid state the bits describe, including which branch wrote.
    state_id: u64,
    /// `CityIndex` slots the bits were read under. Holding the `Arc` keeps
    /// any later city write from reusing it in place (`Arc::make_mut`
    /// copies a shared vector), so the same pointer is the same cities.
    cities: Arc<Vec<u32>>,
    /// `class_can_traverse` of every tile, in map order.
    traversable: Arc<Vec<u8>>,
    zones: Arc<Vec<u32>>,
}

impl Clone for RoutingCache {
    /// Connected-region labels are map-only and can safely be shared across a
    /// branch, while a planned path also depends on unit positions and
    /// diplomacy that the branch is about to change. Keep the cheap `Arc`
    /// labels but discard those path answers and their owner key.
    fn clone(&self) -> Self {
        Self {
            stamp: self.stamp,
            zones: self.zones.clone(),
            founding_areas: self.founding_areas.clone(),
            paths: Vec::new(),
            reverse_fields: Vec::new(),
            city_owner_key: None,
            // Exact on a branch by construction: each entry names the grid
            // state and city slots it was read under. A replacement grid
            // has to prove it descends from that state before reuse.
            kept: self.kept.clone(),
        }
    }
}

/// A multi-source reverse breadth-first field for one route-access context.
///
/// Future route segments intentionally have unit occupancy removed, and their
/// legality depends only on the unit's traversal class, owner, and territory
/// access. Those are exactly the values folded into `access_key`, so every
/// unit sharing that context can read one field and only validate its own
/// immediate step with `can_enter`.
#[derive(Clone)]
struct ReverseFlowField {
    class: TraversalClass,
    access_key: u64,
    goals: Vec<Pos>,
    distance: Arc<Vec<i32>>,
    /// The last complete distance layer. Empty once the field is exhausted.
    frontier: VecDeque<usize>,
}

const MAX_REVERSE_FLOW_FIELDS: usize = 8;

/// What one tile of a movement flood remembers.
///
/// The three floods in `game.rs` — [`Game::flow_past`], [`Game::path_to`] and
/// [`Game::approach_reach`] — were three copies of one relaxation loop and
/// differed in exactly two places: which step test they use, and what entering
/// a zone of control does to the movement recorded on arrival. The step test is
/// a closure on [`Game::relax_movement`]; this trait is the second difference.
///
/// `flow_past` and `path_to` write 0 there, which is the right answer to "can
/// it move on". `approach_reach` keeps the movement and marks the tile as one
/// nothing expands from, which is the right answer to "can it still strike": a
/// unit stopped by a zone of control keeps its unused movement for the blow
/// (`do_attack`, `do_ranged`, `can_pay_melee_entry`).
trait FloodArrival: Copy {
    /// A movement path folds a zone of control into zero movement. An
    /// approach keeps both answers, even when the step spent the last point.
    const ZOC_EXHAUSTS_MOVEMENT: bool;
    /// The unit's own tile, before it has spent anything.
    fn start(moves: f64) -> Self;
    /// A neighbour reached with `rem` movement left, `zoc` telling whether
    /// arriving there entered an enemy zone of control.
    fn arrival(rem: f64, zoc: bool) -> Self;
    /// Movement kept here — the value the relaxation compares.
    fn remaining(self) -> f64;
    /// Whether the flood must not expand past this tile.
    fn stopped(self) -> bool;
}

/// Receives the reached tiles from one movement relaxation.
///
/// Most callers need the historical ordered map. `attack_reach_from_flood`
/// only folds the reached tiles into a separately sorted target list, though,
/// so it can retain the dense flood's discovery order in one contiguous vector
/// instead of materializing a temporary tree first.
trait MovementFloodOutput<V> {
    /// A strike needs movement left after arriving. Other callers also need
    /// the last step, including a costly step taken on a full turn.
    const NEEDS_MOVEMENT_LEFT: bool = false;

    fn reserve_reached(&mut self, count: usize);
    fn push_reached(&mut self, pos: Pos, value: V);

    #[inline]
    fn push_reached_indexed(&mut self, _index: usize, pos: Pos, value: V) {
        self.push_reached(pos, value);
    }
}

impl<V> MovementFloodOutput<V> for BTreeMap<Pos, V> {
    #[inline]
    fn reserve_reached(&mut self, _count: usize) {}

    #[inline]
    fn push_reached(&mut self, pos: Pos, value: V) {
        self.insert(pos, value);
    }
}

/// A flood output for a caller that runs a flood only for its parents.
struct DiscardReached;

impl<V> MovementFloodOutput<V> for DiscardReached {
    #[inline]
    fn reserve_reached(&mut self, _count: usize) {}

    #[inline]
    fn push_reached(&mut self, _pos: Pos, _value: V) {}
}

impl<V> MovementFloodOutput<V> for Vec<(Pos, V)> {
    #[inline]
    fn reserve_reached(&mut self, count: usize) {
        self.reserve(count);
    }

    #[inline]
    fn push_reached(&mut self, pos: Pos, value: V) {
        self.push((pos, value));
    }
}

impl FloodArrival for f64 {
    const ZOC_EXHAUSTS_MOVEMENT: bool = true;

    fn start(moves: f64) -> Self {
        moves
    }

    fn arrival(rem: f64, zoc: bool) -> Self {
        if zoc {
            0.0 // entering enemy ZOC ends movement
        } else {
            rem
        }
    }

    fn remaining(self) -> f64 {
        self
    }

    fn stopped(self) -> bool {
        false // zero movement already stops the expansion
    }
}

impl FloodArrival for (f64, bool) {
    const ZOC_EXHAUSTS_MOVEMENT: bool = false;

    fn start(moves: f64) -> Self {
        (moves, false)
    }

    fn arrival(rem: f64, zoc: bool) -> Self {
        (rem, zoc)
    }

    fn remaining(self) -> f64 {
        self.0
    }

    fn stopped(self) -> bool {
        self.1
    }
}

/// The terms of [`Game::unit_max_moves_at`] which name the unit rather than
/// the tile: which unit's allowance a tile is read for, and whether a linked
/// pair takes the slower of the two. A movement flood asks that question once
/// per neighbour of every tile it expands and the answer cannot change between
/// them, so [`Game::relax_movement`] settles it once and then only reads the
/// tile.
#[derive(Clone, Copy)]
enum MovesCap {
    /// The unit's own allowance.
    Own,
    /// A linked escort's allowance, in place of the unit's own.
    Peer(u32),
    /// The slower of the unit's own and the linked peer's.
    Min(u32),
}

/// The terms of [`Game::formation_enters_enemy_zoc`] which name the formation
/// rather than the tile: which units of a linked pair are subject to zone of
/// control at all. Hoisted for the same reason as [`MovesCap`] — `unit_ignores_zoc`
/// is a ruleset lookup and a handful of string comparisons, and the flood was
/// paying for it once per neighbour.
#[derive(Clone, Copy)]
struct ZocTest<'a> {
    /// The moving unit, unless it ignores zone of control.
    mover: Option<ZocMover<'a>>,
    /// Its linked peer, when this unit leads the pair and the peer does not
    /// ignore zone of control.
    peer: Option<ZocMover<'a>>,
    tables: &'a zone_of_control::ZocTables,
    names: &'static zone_of_control::ZocNames,
}

/// Once exemptions are settled, only the owner and the faith of a
/// religious unit affect which neighbours can stop it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ZocMover<'a> {
    owner: usize,
    religion: Option<&'a str>,
    war_mask: Option<u64>,
    enemy_has_cities: bool,
}

#[derive(Default)]
struct RouteScratch {
    astar_frontier: route_frontier::RouteFrontier,
    bfs_frontier: VecDeque<(Pos, usize)>,
    path: Vec<Pos>,
    parent: Vec<u32>,
    seen: Vec<bool>,
    distance: Vec<i32>,
    astar_touched: Vec<usize>,
    bfs_touched: Vec<usize>,
    /// Dense movement-flood state. The old flood used a `BTreeMap<Pos, V>`
    /// for every relaxation; these vectors keep the same strict-improvement
    /// and LIFO visitation order while replacing tree descent with array
    /// reads. `movement_touched` is the only part reset between floods.
    movement_frontier: Vec<usize>,
    /// Max-remaining-movement frontier `(rem.to_bits(), tile_index)` for
    /// non-parent-recording floods (`flow_past_into`), guaranteeing each
    /// reached tile is expanded at most once.
    movement_heap: std::collections::BinaryHeap<(u64, usize)>,
    movement_touched: Vec<usize>,
    /// Negative infinity until reached. A spent arrival has a real score
    /// of zero, and may still get a better route later in the same flood.
    movement_score: Vec<f64>,
    /// Highest movement score already expanded from each tile in this flood,
    /// kept alongside `movement_score` and reset in the same touched pass.
    movement_expanded: Vec<f64>,
    /// The formation and board stay fixed throughout one movement flood.
    /// An arrival can improve a tile repeatedly; its ZOC answer cannot.
    /// Reset with `movement_touched` before the next flood, even for another
    /// unit or after direct board edits between read-only queries.
    movement_zoc: Vec<Option<bool>>,
}

impl Clone for RouteScratch {
    /// A route search mutates every scratch vector. Reusing a parent's
    /// frontier would copy the largest transient allocation in a branch for
    /// no semantic benefit; a fresh scratch area grows only if the branch
    /// actually asks for a route.
    fn clone(&self) -> Self {
        Self::default()
    }
}

#[derive(Clone)]
struct PlannedRoute {
    unit: u32,
    target: Pos,
    range: i32,
    /// Diplomatic and city-ownership state which made the path legal. The
    /// routing cache already expires at every new turn and map mutation; this
    /// compact key catches same-turn deals, wars, civics, and city transfers
    /// without rescanning the complete remaining path before every step.
    access_key: u64,
    /// Complete path including the position where it was planned and the
    /// stopping tile. Looking up the unit's live position makes repeated
    /// calls before a move harmless and advances naturally after one.
    path: Vec<Pos>,
}

/// Everything a player's luxury access is counted from, taken once rather
/// than once per luxury: their own connected resources, those of the
/// city-states they are suzerain of, and those of an Amani host.
struct LuxuryHoldings {
    own: crate::fast_map::FastMap<Name, i32>,
    clients: Vec<crate::fast_map::FastMap<Name, i32>>,
    amani: Option<crate::fast_map::FastMap<Name, i32>>,
}

/// Everything one Loyalty tick needs to apply atomically. Free Cities keep
/// the per-civilization pressure as a ledger until their second revolt, when
/// the civilization that exerted the most total pressure receives the city.
#[derive(Default)]
struct LoyaltyChange {
    delta: f64,
    foreign_pressure: BTreeMap<usize, f64>,
    locked: bool,
}

/// The seats in a game, each shared until it is written to.
///
/// A game is cloned to look ahead, and a seat carries everything that player
/// has ever learned — its explored map, its counters, its trees. A branch
/// that moves one unit changes at most one seat, so copying all of them per
/// branch was most of what cloning a game cost.
///
/// Indexing mutably is what copies a seat, and every write already goes
/// through that, so nothing can write through the sharing by accident.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(from = "Vec<Player>", into = "Vec<Player>")]
pub struct Players(
    Vec<(Arc<Player>, u64)>,
    /// Bumped by every route that can reach a `&mut Player`: `get_mut`,
    /// `IndexMut::index_mut`, `iter_mut`, and `push`. That is the whole
    /// mutation surface — the wrapped `Vec` is private and nothing else in
    /// this file reaches inside it — so a caller can tell "no seat changed"
    /// from one cheap integer compare instead of re-deriving an answer that
    /// reads the roster. `Game::suzerain_input_map` and
    /// `Game::visibility_viewers` key their per-ask caches off this.
    u64,
    /// The same counter, except that [`Players::sight_mut`] leaves it alone:
    /// it moves for every write but those to a seat's sight memory. See
    /// [`Players::epoch_beyond_sight`].
    u64,
    /// Per-seat full write epochs parallel to `self.0`: incremented on every
    /// mutable access to seat `index` (including `sight_mut` and policy
    /// toggles) while keeping `self.0` as `(Arc<Player>, u64)`.
    Vec<u64>,
);

#[cfg(test)]
#[path = "game/players_stamp_tests.rs"]
mod players_stamp_tests;

/// A `Players` write stamp no other roster in this process has used or will.
///
/// ★ Caches outlive the `Game` that filled them. Thread-local caches keyed by
/// a seat's epoch compare stamps across boards. When every roster counted from
/// its own zero, a look-ahead clone that wrote a seat and the game it came
/// from, writing the same seat a moment later, stamped the same number: on an
/// Archipelago game a Vietnam with no pantheon was paid a priced pantheon's
/// Faith on three of its plots and changed which citizens it worked. Every
/// stamp is now drawn once in the process (a thread prefix and a per-thread
/// count, so writers never contend). A clone that writes nothing keeps the
/// stamps it copied, which is right: its seats are the same. Readers compare
/// stamps for equality only.
#[inline]
fn fresh_players_stamp() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static THREADS: AtomicU64 = AtomicU64::new(1);
    thread_local! {
        static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    NEXT.with(|next| {
        let mut stamp = next.get();
        if stamp == 0 {
            stamp = THREADS.fetch_add(1, Ordering::Relaxed) << 40;
        }
        stamp += 1;
        next.set(stamp);
        stamp
    })
}

impl Players {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn push(&mut self, player: Player) {
        self.mark_written();
        self.0.push((Arc::new(player), self.2));
        self.3.push(fresh_players_stamp());
    }

    /// Move both counters: every write route but [`Self::sight_mut`].
    #[inline]
    fn mark_written(&mut self) {
        let stamp = fresh_players_stamp();
        self.1 = stamp;
        self.2 = stamp;
    }

    #[inline]
    pub fn get(&self, index: usize) -> Option<&Player> {
        self.0.get(index).map(|(seat, _)| &**seat)
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut Player> {
        self.mark_written();
        let next = self.2;
        if let Some(full) = self.3.get_mut(index) {
            *full = fresh_players_stamp();
        }
        self.0.get_mut(index).map(|(seat, epoch)| {
            *epoch = next;
            Arc::make_mut(seat)
        })
    }

    /// What a sight sweep writes on seat `index`, and nothing else of it: the
    /// ground it has explored and, through [`PlayerSight::memory`], what it
    /// saw this turn, the units it last saw, and the tiles and cities it
    /// remembers.
    ///
    /// Moves [`Self::epoch`] like every write, but not
    /// [`Self::epoch_beyond_sight`], which is the whole point: every move a
    /// unit makes sweeps its owner's sight, and a cache of something that
    /// reads none of these fields need not be dropped for it. The borrow
    /// hands out these fields alone, so the narrower counter cannot miss a
    /// write to any other.
    ///
    /// Panics when `index` is out of range, as indexing does.
    pub(crate) fn sight_mut(&mut self, index: usize) -> PlayerSight<'_> {
        self.1 = fresh_players_stamp();
        self.3[index] = fresh_players_stamp();
        let Player {
            explored, aside, ..
        } = Arc::make_mut(&mut self.0[index].0);
        PlayerSight { explored, aside }
    }

    /// Mutate ONLY seat `index`'s slotted policy set for a scoped what-if
    /// (`Game::with_toggled_policy`) that always restores the exact original
    /// set before returning, keeping `epoch_beyond_sight()` and `seat_epoch`
    /// warm for unrelated caches (`suzerain_stable`, `player_fast` tech/civic
    /// bitsets).
    #[inline]
    pub(in crate::game) fn mutate_policies_only(
        &mut self,
        index: usize,
        f: impl FnOnce(&mut BTreeSet<Name>),
    ) {
        self.3[index] = fresh_players_stamp();
        f(&mut Arc::make_mut(&mut self.0[index].0).policies);
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Player> + ExactSizeIterator {
        self.0.iter().map(|(seat, _)| &**seat)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Player> {
        self.mark_written();
        let next = self.2;
        for full in &mut self.3 {
            *full = fresh_players_stamp();
        }
        self.0.iter_mut().map(move |(seat, epoch)| {
            *epoch = next;
            Arc::make_mut(seat)
        })
    }

    /// Seat `player` at `index`, in place of whoever sat there.
    ///
    /// `players[index] = player` says the same thing and costs a whole seat
    /// more: indexing mutably copies a shared seat before handing it out, so
    /// the assignment copied everything the old player had ever learned and
    /// dropped the copy on the next line. A decision view replaces every
    /// seat but the observer's with a redacted one, and it is a fresh clone,
    /// so every one of those seats was shared (`Game::player_decision_view`).
    /// The roster's epoch moves exactly as it does for the assignment.
    ///
    /// Panics when `index` is out of range, as the assignment does.
    pub fn replace(&mut self, index: usize, player: Player) {
        self.mark_written();
        self.3[index] = fresh_players_stamp();
        self.0[index] = (Arc::new(player), self.2);
    }

    /// See the tuple field's doc comment.
    #[inline]
    fn epoch(&self) -> u64 {
        self.1
    }

    /// [`Self::epoch`] without the writes [`Self::sight_mut`] makes: equal
    /// on two reads when no seat changed anything but its sight memory.
    #[inline]
    fn epoch_beyond_sight(&self) -> u64 {
        self.2
    }

    /// Per-seat non-sight write epoch: only changes when `index` itself is
    /// mutably accessed outside [`Self::sight_mut`].
    #[inline]
    pub(in crate::game) fn seat_epoch(&self, index: usize) -> Option<u64> {
        self.0.get(index).map(|(_, epoch)| *epoch)
    }

    /// Per-seat full write epoch: increments on every mutable access to
    /// seat `index` (including [`Self::sight_mut`] and policy toggles),
    /// unaffected by writes to other seats.
    #[inline]
    pub(in crate::game) fn seat_full_epoch(&self, index: usize) -> Option<u64> {
        self.3.get(index).copied()
    }
}

/// What [`Players::sight_mut`] lends: one seat's sight memory, and only it.
pub(crate) struct PlayerSight<'a> {
    pub(crate) explored: &'a mut crate::explored_set::ExploredSet,
    aside: &'a mut SharedAside,
}

impl<'a> PlayerSight<'a> {
    /// The whole of the seat's sight memory. A seat whose memory another
    /// branch still shares copies it here, as `Player`'s `DerefMut` does, so
    /// a sweep that only adds explored ground never asks for this.
    pub(crate) fn memory(self) -> SightMemory<'a> {
        self.aside.1 = fresh_players_stamp();
        let aside = Arc::make_mut(&mut self.aside.0);
        SightMemory {
            explored: self.explored,
            turn_visible: &mut aside.turn_visible,
            turn_visible_bits: &mut aside.turn_visible_bits,
            turn_units: &mut aside.turn_units,
            remembered_tiles: &mut aside.remembered_tiles,
            remembered_cities: &mut aside.remembered_cities,
        }
    }
}

/// One seat's sight memory, written: see [`PlayerSight::memory`].
pub(crate) struct SightMemory<'a> {
    pub(crate) explored: &'a mut crate::explored_set::ExploredSet,
    pub(crate) turn_visible: &'a mut BTreeSet<Pos>,
    pub(crate) turn_visible_bits: &'a mut TurnSightBits,
    pub(crate) turn_units: &'a mut BTreeMap<u32, Unit>,
    pub(crate) remembered_tiles: &'a mut TileMemory,
    pub(crate) remembered_cities: &'a mut BTreeMap<u32, RememberedCity>,
}

impl std::ops::Index<usize> for Players {
    type Output = Player;

    #[inline]
    fn index(&self, index: usize) -> &Player {
        &self.0[index].0
    }
}

impl std::ops::IndexMut<usize> for Players {
    #[inline]
    fn index_mut(&mut self, index: usize) -> &mut Player {
        self.mark_written();
        let next = self.2;
        self.3[index] = fresh_players_stamp();
        let (seat, epoch) = &mut self.0[index];
        *epoch = next;
        Arc::make_mut(seat)
    }
}

impl<'a> IntoIterator for &'a Players {
    type Item = &'a Player;
    type IntoIter = std::iter::Map<
        std::slice::Iter<'a, (Arc<Player>, u64)>,
        fn(&'a (Arc<Player>, u64)) -> &'a Player,
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(|(seat, _)| &**seat)
    }
}

impl From<Vec<Player>> for Players {
    fn from(players: Vec<Player>) -> Players {
        players.into_iter().collect()
    }
}

impl From<Players> for Vec<Player> {
    fn from(players: Players) -> Vec<Player> {
        players
            .0
            .into_iter()
            .map(|(seat, _)| Arc::try_unwrap(seat).unwrap_or_else(|shared| (*shared).clone()))
            .collect()
    }
}

impl FromIterator<Player> for Players {
    fn from_iter<I: IntoIterator<Item = Player>>(players: I) -> Players {
        let stamp = fresh_players_stamp();
        let vec: Vec<(Arc<Player>, u64)> = players
            .into_iter()
            .map(|seat| (Arc::new(seat), stamp))
            .collect();
        let full = vec.iter().map(|_| fresh_players_stamp()).collect();
        Players(vec, stamp, stamp, full)
    }
}

/// The historic moments a game has recorded, shared until written to.
///
/// Events only accumulate, and a game cloned to look ahead almost never adds
/// one — but it was copying every event ever recorded, each with its own
/// category and prose, and that grew with the length of the game.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(from = "Vec<Event>", into = "Vec<Event>")]
pub struct EventLog(Arc<Vec<Event>>);

impl std::ops::Deref for EventLog {
    type Target = Vec<Event>;

    fn deref(&self) -> &Vec<Event> {
        &self.0
    }
}

/// Taking the log mutably is what copies it.
impl std::ops::DerefMut for EventLog {
    fn deref_mut(&mut self) -> &mut Vec<Event> {
        Arc::make_mut(&mut self.0)
    }
}

impl From<Vec<Event>> for EventLog {
    fn from(events: Vec<Event>) -> EventLog {
        EventLog(Arc::new(events))
    }
}

impl From<EventLog> for Vec<Event> {
    fn from(log: EventLog) -> Vec<Event> {
        Arc::try_unwrap(log.0).unwrap_or_else(|shared| (*shared).clone())
    }
}

// `track_fog_memory` is `#[serde(skip, default = "yes")]`, so this is the
// deserialization default that keeps fog tracking on for every save and the
// normal runtime path. `skip` elides the call site the compiler can see, so it
// reports the function as unused; it is not.
#[allow(dead_code)]
fn yes() -> bool {
    true
}

/// Runtime-only coalescing state for observation maintenance.
///
/// A game clone is a new simulation branch, not a continuation of the
/// caller's stack frame, so it deliberately starts outside any surrounding
/// batch. The ordinary `Game` clone can therefore stay derived while tactical
/// lookahead never inherits an unfinished refresh.
#[derive(Default)]
struct VisibilityBatch {
    depth: usize,
    refresh_all: bool,
    refresh_teams: BTreeSet<usize>,
}

/// A runtime vector shared between a game and its disposable branches.
/// Visibility snapshot coverage is derived state; branches that never publish
/// an observation can keep the parent allocation without copying it, while a
/// real refresh gets an owned vector through `Arc::make_mut`.
#[derive(Default)]
struct SharedVec<T>(Arc<Vec<T>>);

/// Copy-on-write `BTreeMap` backed by `Option<Arc<BTreeMap<K, V>>>`.
///
/// Empty maps allocate nothing on creation, clone, or drop; non-empty maps
/// clone in O(1) across `Game::clone`, `Game::speculative_clone`,
/// `player_decision_view`, and `Player::clone`, detaching via `Arc::make_mut`
/// only when mutated. Serializes identically to `BTreeMap<K, V>`.
static NEXT_COW_STATE_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[inline]
fn next_cow_state_id() -> u64 {
    NEXT_COW_STATE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[derive(Debug)]
pub struct CowMap<K, V> {
    inner: Option<Arc<BTreeMap<K, V>>>,
    state_id: u64,
}

impl<K: 'static, V: 'static> CowMap<K, V> {
    const EMPTY_REF: &'static BTreeMap<K, V> = &BTreeMap::new();

    #[inline]
    pub const fn new() -> Self {
        Self {
            inner: None,
            state_id: 0,
        }
    }

    /// Monotonic token uniquely identifying the contents state of this map
    /// (`0` when empty/cleared; copied verbatim on `Clone` and bumped on every
    /// mutation, including in-place mutations via `DerefMut`).
    #[inline]
    pub(crate) fn state_id(&self) -> u64 {
        self.state_id
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.inner.as_ref().is_none_or(|m| m.is_empty())
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.inner.as_ref().map_or(0, |m| m.len())
    }

    #[inline]
    pub fn clear(&mut self) {
        self.inner = None;
        self.state_id = 0;
    }

    #[inline]
    pub fn insert(&mut self, key: K, value: V) -> Option<V>
    where
        K: Ord + Clone,
        V: Clone,
    {
        self.state_id = next_cow_state_id();
        Arc::make_mut(self.inner.get_or_insert_with(|| Arc::new(BTreeMap::new())))
            .insert(key, value)
    }

    #[inline]
    pub fn entry(&mut self, key: K) -> std::collections::btree_map::Entry<'_, K, V>
    where
        K: Ord + Clone,
        V: Clone,
    {
        self.state_id = next_cow_state_id();
        Arc::make_mut(self.inner.get_or_insert_with(|| Arc::new(BTreeMap::new()))).entry(key)
    }

    #[inline]
    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: std::borrow::Borrow<Q> + Ord + Clone,
        Q: Ord + ?Sized,
        V: Clone,
    {
        if self.inner.as_ref().is_none_or(|m| !m.contains_key(key)) {
            return None;
        }
        self.state_id = next_cow_state_id();
        Arc::make_mut(self.inner.as_mut().expect("checked present")).get_mut(key)
    }

    #[inline]
    pub fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: std::borrow::Borrow<Q> + Ord + Clone,
        Q: Ord + ?Sized,
        V: Clone,
    {
        if self.inner.as_ref().is_none_or(|m| !m.contains_key(key)) {
            return None;
        }
        self.state_id = next_cow_state_id();
        Arc::make_mut(self.inner.as_mut().expect("checked present")).remove(key)
    }

    #[inline]
    pub fn retain<F>(&mut self, f: F)
    where
        K: Ord + Clone,
        V: Clone,
        F: FnMut(&K, &mut V) -> bool,
    {
        if self.inner.is_none() {
            return;
        }
        self.state_id = next_cow_state_id();
        Arc::make_mut(self.inner.as_mut().expect("checked some")).retain(f);
    }

    #[inline]
    pub fn into_inner(self) -> BTreeMap<K, V>
    where
        K: Clone,
        V: Clone,
    {
        self.inner.map(Arc::unwrap_or_clone).unwrap_or_default()
    }
}

impl<K: 'static, V: 'static> Default for CowMap<K, V> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> Clone for CowMap<K, V> {
    #[inline]
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.as_ref().map(Arc::clone),
            state_id: self.state_id,
        }
    }
}

impl<K: 'static, V: 'static> std::ops::Deref for CowMap<K, V> {
    type Target = BTreeMap<K, V>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        match self.inner.as_deref() {
            Some(map) => map,
            None => Self::EMPTY_REF,
        }
    }
}

impl<K: Clone + 'static, V: Clone + 'static> std::ops::DerefMut for CowMap<K, V> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.state_id = next_cow_state_id();
        Arc::make_mut(self.inner.get_or_insert_with(|| Arc::new(BTreeMap::new())))
    }
}

impl<K, Q, V> std::ops::Index<&Q> for CowMap<K, V>
where
    K: Ord + std::borrow::Borrow<Q> + 'static,
    Q: Ord + ?Sized,
    V: 'static,
{
    type Output = V;

    #[inline]
    fn index(&self, key: &Q) -> &Self::Output {
        &(**self)[key]
    }
}

impl<K: PartialEq + 'static, V: PartialEq + 'static> PartialEq for CowMap<K, V> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        match (&self.inner, &other.inner) {
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => true,
            _ => **self == **other,
        }
    }
}

impl<K: Eq + 'static, V: Eq + 'static> Eq for CowMap<K, V> {}

impl<K: PartialEq + 'static, V: PartialEq + 'static> PartialEq<BTreeMap<K, V>> for CowMap<K, V> {
    #[inline]
    fn eq(&self, other: &BTreeMap<K, V>) -> bool {
        **self == *other
    }
}

impl<K: 'static, V: 'static> From<BTreeMap<K, V>> for CowMap<K, V> {
    #[inline]
    fn from(map: BTreeMap<K, V>) -> Self {
        if map.is_empty() {
            Self::new()
        } else {
            Self {
                inner: Some(Arc::new(map)),
                state_id: next_cow_state_id(),
            }
        }
    }
}

impl<K: Ord + 'static, V: 'static> FromIterator<(K, V)> for CowMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        Self::from(BTreeMap::from_iter(iter))
    }
}

impl<K: Ord + Clone + 'static, V: Clone + 'static> Extend<(K, V)> for CowMap<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, iter: I) {
        let mut iter = iter.into_iter();
        if let Some(first) = iter.next() {
            let map = &mut **self;
            map.insert(first.0, first.1);
            map.extend(iter);
        }
    }
}

impl<'a, K: 'static, V: 'static> IntoIterator for &'a CowMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = std::collections::btree_map::Iter<'a, K, V>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        (**self).iter()
    }
}

impl<'a, K: Clone + 'static, V: Clone + 'static> IntoIterator for &'a mut CowMap<K, V> {
    type Item = (&'a K, &'a mut V);
    type IntoIter = std::collections::btree_map::IterMut<'a, K, V>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        (**self).iter_mut()
    }
}

impl<K: Clone + 'static, V: Clone + 'static> IntoIterator for CowMap<K, V> {
    type Item = (K, V);
    type IntoIter = std::collections::btree_map::IntoIter<K, V>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.into_inner().into_iter()
    }
}

impl<K: Serialize + 'static, V: Serialize + 'static> Serialize for CowMap<K, V> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (**self).serialize(serializer)
    }
}

impl<'de, K, V> Deserialize<'de> for CowMap<K, V>
where
    K: Ord + Deserialize<'de> + 'static,
    V: Deserialize<'de> + 'static,
{
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        BTreeMap::<K, V>::deserialize(deserializer).map(Self::from)
    }
}

/// Copy-on-write `BTreeSet` backed by `Option<Arc<BTreeSet<T>>>`.
///
/// Empty sets allocate nothing on creation, clone, or drop; non-empty sets
/// clone in O(1) across `Game::clone`, `Game::speculative_clone`,
/// `player_decision_view`, and `Player::clone`. Serializes identically to
/// `BTreeSet<T>`.
#[derive(Debug)]
pub struct CowSet<T> {
    inner: Option<Arc<BTreeSet<T>>>,
    state_id: u64,
}

impl<T: 'static> CowSet<T> {
    const EMPTY_REF: &'static BTreeSet<T> = &BTreeSet::new();

    #[inline]
    pub const fn new() -> Self {
        Self {
            inner: None,
            state_id: 0,
        }
    }

    /// Monotonic token uniquely identifying the contents state of this set
    /// (`0` when empty/cleared; copied verbatim on `Clone` and bumped on every
    /// mutation, including in-place mutations via `DerefMut`).
    #[inline]
    pub(crate) fn state_id(&self) -> u64 {
        self.state_id
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.inner.as_ref().is_none_or(|s| s.is_empty())
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.inner.as_ref().map_or(0, |s| s.len())
    }

    #[inline]
    pub fn clear(&mut self) {
        self.inner = None;
        self.state_id = 0;
    }

    #[inline]
    pub fn insert(&mut self, value: T) -> bool
    where
        T: Ord + Clone,
    {
        if self.inner.as_ref().is_some_and(|s| s.contains(&value)) {
            return false;
        }
        self.state_id = next_cow_state_id();
        Arc::make_mut(self.inner.get_or_insert_with(|| Arc::new(BTreeSet::new()))).insert(value)
    }

    #[inline]
    pub fn remove<Q>(&mut self, value: &Q) -> bool
    where
        T: std::borrow::Borrow<Q> + Ord + Clone,
        Q: Ord + ?Sized,
    {
        if self.inner.as_ref().is_none_or(|s| !s.contains(value)) {
            return false;
        }
        self.state_id = next_cow_state_id();
        Arc::make_mut(self.inner.as_mut().expect("checked present")).remove(value)
    }

    #[inline]
    pub fn retain<F>(&mut self, f: F)
    where
        T: Ord + Clone,
        F: FnMut(&T) -> bool,
    {
        if self.inner.is_none() {
            return;
        }
        self.state_id = next_cow_state_id();
        Arc::make_mut(self.inner.as_mut().expect("checked some")).retain(f);
    }

    #[inline]
    pub fn into_inner(self) -> BTreeSet<T>
    where
        T: Clone,
    {
        self.inner.map(Arc::unwrap_or_clone).unwrap_or_default()
    }
}

impl<T: 'static> Default for CowSet<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Clone for CowSet<T> {
    #[inline]
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.as_ref().map(Arc::clone),
            state_id: self.state_id,
        }
    }
}

impl<T: 'static> std::ops::Deref for CowSet<T> {
    type Target = BTreeSet<T>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        match self.inner.as_deref() {
            Some(set) => set,
            None => Self::EMPTY_REF,
        }
    }
}

impl<T: Clone + 'static> std::ops::DerefMut for CowSet<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.state_id = next_cow_state_id();
        Arc::make_mut(self.inner.get_or_insert_with(|| Arc::new(BTreeSet::new())))
    }
}

impl<T: PartialEq + 'static> PartialEq for CowSet<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        match (&self.inner, &other.inner) {
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => true,
            _ => **self == **other,
        }
    }
}

impl<T: Eq + 'static> Eq for CowSet<T> {}

impl<T: PartialEq + 'static> PartialEq<BTreeSet<T>> for CowSet<T> {
    #[inline]
    fn eq(&self, other: &BTreeSet<T>) -> bool {
        **self == *other
    }
}

impl<T: 'static> From<BTreeSet<T>> for CowSet<T> {
    #[inline]
    fn from(set: BTreeSet<T>) -> Self {
        if set.is_empty() {
            Self::new()
        } else {
            Self {
                inner: Some(Arc::new(set)),
                state_id: next_cow_state_id(),
            }
        }
    }
}

impl<T: Ord + 'static> FromIterator<T> for CowSet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self::from(BTreeSet::from_iter(iter))
    }
}

impl<T: Ord + Clone + 'static> Extend<T> for CowSet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        let mut iter = iter.into_iter();
        if let Some(first) = iter.next() {
            let set = &mut **self;
            set.insert(first);
            set.extend(iter);
        }
    }
}

impl<'a, T: 'static> IntoIterator for &'a CowSet<T> {
    type Item = &'a T;
    type IntoIter = std::collections::btree_set::Iter<'a, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        (**self).iter()
    }
}

impl<T: Clone + 'static> IntoIterator for CowSet<T> {
    type Item = T;
    type IntoIter = std::collections::btree_set::IntoIter<T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.into_inner().into_iter()
    }
}

impl<T: Serialize + 'static> Serialize for CowSet<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (**self).serialize(serializer)
    }
}

impl<'de, T> Deserialize<'de> for CowSet<T>
where
    T: Ord + Deserialize<'de> + 'static,
{
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        BTreeSet::<T>::deserialize(deserializer).map(Self::from)
    }
}

/// What one seat's remembered map was last taken under; see
/// `Game::refresh_visibility_snapshot_with_world`. Zero stamps assume
/// nothing.
#[derive(Clone, Default)]
struct MemoryUnder {
    /// Everything the pass read (`memory_stamp_with_world`).
    stamp: u64,
    /// The narrower part the tile memory is drawn from, less the map's own
    /// writes (`tile_memory_stamp`).
    tiles: u64,
    /// The map's write chain at the pass: the tiles opened since are
    /// `TileGrid::writes_since` this.
    chain: u64,
    /// The tiles reconciled on `turn` and not written since: this pass's
    /// sight, and what the turn's earlier passes covered.
    covered: TileBits,
    /// The tiles in sight at the pass, which bound its early return.
    sight: TileBits,
    /// The turn the pass marked every covered tile seen on.
    turn: u32,
    /// Fast-skip memo for `Game::record_turn_visibility` sharing `sight` so
    /// no extra heap `TileBits` is allocated or cloned on `SharedVec` detach.
    turn_vis_unit_epoch: u64,
    turn_vis_seat_epoch: u64,
    turn_vis_extra_stamp: u64,
    turn_vis_map_len: u32,
    turn_vis_flags: u8,
    /// True when populated by the explored-only (`!keeps_memory`) fast path,
    /// where `covered` persists across turns while `explored_state_id` matches.
    explored_only: bool,
    explored_state_id: u64,
    /// Bitmask of owners of cities or defending districts visible in `sight`,
    /// or `u64::MAX` when falling back to the global `memory_world_stamp`.
    city_owners_mask: u64,
    /// Per-seat city memory stamp keyed only on `city_owners_mask`, location
    /// stamp, vision geometry, and seat memory lengths.
    city_world_stamp: u64,
}

impl<T> Clone for SharedVec<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> std::ops::Deref for SharedVec<T> {
    type Target = Vec<T>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T: Clone> std::ops::DerefMut for SharedVec<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}

/// Below this many total seats, cloning the final position for worker-local
/// visibility caches costs more than the ray sweeps it replaces. Paired
/// release runs were neutral at 20 seats and positive at 50; keep ordinary
/// games on the already cache-efficient serial path.
const PARALLEL_VISIBILITY_MIN_PLAYERS: usize = 32;

impl Clone for VisibilityBatch {
    fn clone(&self) -> Self {
        Self::default()
    }
}

fn bump(p: &mut Player, key: &str) {
    if let Some(v) = p.counters.get_mut(key) {
        *v += 1;
    } else {
        p.counters.insert(key.to_string(), 1);
    }
}

// ------------------------------------------------------------------ entities

fn lvl1() -> i32 {
    1
}

fn one_attack() -> i32 {
    1
}

fn one_u32() -> u32 {
    1
}

/// Aggregate combat output and Production investment for one unit kind.
///
/// Completed lives are folded into a player's saved ledger when a unit leaves
/// play. [`Game::unit_lifetime_stats`] adds the units still on the field, so a
/// finished battle has one observation for every unit it fielded rather than
/// silently dropping the survivors.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct UnitLifetimeStats {
    pub units: u64,
    pub damage_dealt: u64,
    pub production_cost: f64,
}

impl UnitLifetimeStats {
    fn observe(&mut self, unit: &Unit, production_cost: f64) {
        self.units = self.units.saturating_add(1);
        self.damage_dealt = self.damage_dealt.saturating_add(unit.damage_dealt);
        self.production_cost += production_cost;
    }

    /// Mean enemy-unit HP removed over one observed life.
    pub fn average_damage(&self) -> Option<f64> {
        (self.units > 0).then(|| self.damage_dealt as f64 / self.units as f64)
    }

    /// Mean Production invested in one observed unit.
    pub fn average_production_cost(&self) -> Option<f64> {
        (self.units > 0).then(|| self.production_cost / self.units as f64)
    }

    /// Enemy-unit HP removed per point of Production invested.
    pub fn damage_per_production(&self) -> Option<f64> {
        (self.production_cost > 0.0).then(|| self.damage_dealt as f64 / self.production_cost)
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Unit {
    pub id: u32,
    #[serde(rename = "type")]
    pub kind: Name,
    pub owner: usize,
    pub pos: Pos,
    pub hp: i32,
    /// Enemy-unit hit points this unit has actually removed over its life.
    /// Killing blows are capped at the victim's remaining health, so overkill
    /// cannot make one unit look more productive than another. The counter
    /// survives saves, promotions, and upgrades with the unit.
    #[serde(default)]
    pub damage_dealt: u64,
    /// Production represented by this unit when it entered play. Directly
    /// trained formations use their 1.5x/2x price and combined formations add
    /// their constituents, so the lifetime ledger measures the investment
    /// that produced the combat output rather than today's upgrade target.
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub production_cost: f64,
    pub moves_left: f64,
    pub charges: i32,
    #[serde(default)]
    pub xp: i64,
    /// Cumulative album sales from successful Rock Band concerts. This is
    /// added to the next concert's Tourism multiplier.
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub album_sales: i64,
    #[serde(default = "lvl1")]
    pub level: i32,
    /// Chosen nodes from this unit class's promotion tree.
    #[serde(default)]
    pub promotions: BTreeSet<Name>,
    /// Patron Saint grants a second choice after this unit's first promotion.
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub extra_first_promotion: bool,
    /// Exempt from strategic-resource maintenance: what a meteor and a
    /// Hippodrome bring, for as long as the unit lives.
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub free_upkeep: bool,
    /// 0 = unit, 1 = Corps/Fleet, 2 = Army/Armada.
    #[serde(default)]
    pub formation: u8,
    /// Symmetric escort/support link. Linked units occupy and move on one tile.
    #[serde(default)]
    pub linked_to: Option<u32>,
    /// Religious units retain the majority religion of their purchase city.
    #[serde(default)]
    pub religion: Option<String>,
    #[serde(
        default = "one_attack",
        skip_serializing_if = "crate::obs::no_page_reads"
    )]
    pub attacks_left: i32,
    #[serde(default)]
    pub moved: bool,
    #[serde(default)]
    pub fortified: bool,
    /// Consecutive inactive/fortified turns, capped at two for +3/+6 CS.
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub fortify_turns: i32,
    /// Whether the unit moved or acted since its last turn began. Healing and
    /// siege setup both depend on this rather than on remaining movement.
    #[serde(default)]
    pub acted: bool,
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub zoc_stopped: bool,
    /// The host's own `Unit:IsEmbarked` reading, pinned to the position it was
    /// observed on. While the unit stands there it wins over the "its tile is
    /// water" derivation; a unit the board has moved, and an older export that
    /// carries no flag, derive from the tile. See `unit_is_embarked_at`.
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub host_embarked: Option<(Pos, bool)>,
    /// Snapshot taken when this unit's turn begins. A unit may leave a ZOC
    /// as its first action, but attacking before leaving forfeits that move.
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub started_turn_in_zoc: bool,
    /// Fighters on patrol can intercept hostile air missions adjacent to the
    /// selected deployment hex. Their base remains in `pos`.
    #[serde(default)]
    pub air_patrol: bool,
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub air_patrol_pos: Option<Pos>,
    /// Permanent movement granted when the unit is trained (for example by
    /// the Royal Navy Dockyard).
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub bonus_moves: f64,
    /// What Natural Wonders taught the unit: bits of `game/wonder_visits.rs`.
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub wonder_lore: u8,
    /// Permanent combat-experience modifier inherited from the training
    /// city's military infrastructure.
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub xp_bonus_pct: f64,
    /// Original city-state owner and expiry for a military levy. These fields
    /// are save-compatible and remain empty for ordinary units.
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub levied_from: Option<usize>,
    #[serde(default, skip_serializing_if = "crate::obs::no_page_reads")]
    pub levied_until: u32,
}

const OWNER_SIGHT_EPOCH_SLOTS: usize = 32;
const OWNER_SIGHT_LOCAL_MAX: u32 = 0x00ff_ffff;

#[inline]
fn next_units_sight_gen() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The unit roster shared by game clones and search branches.
///
/// A branch normally reads many units and writes only the handful named by its
/// action.  Keeping the roster as an immutable `Arc` snapshot means cloning a
/// position copies neither the map nor any unit. The roster keeps ID order
/// in contiguous storage; its hash index only answers lookups. The first
/// branch write makes a shallow copy (its values are still `Arc`s), then
/// `get_mut` clones only
/// the unit being edited.  Insertions and removals are likewise local to the
/// branch.  This is the unit equivalent of [`Players`]' copy-on-write seats,
/// with the extra per-unit indirection making combat lookahead proportional to
/// the units it actually touches rather than to the whole army.
pub struct Units(
    Arc<IdMap<Arc<Unit>>>,
    BTreeSet<u32>,
    u64,
    u64,
    u64,
    std::cell::RefCell<Option<Arc<Vec<Vec<u32>>>>>,
    u64,
    std::cell::Cell<Option<(usize, u64)>>,
    std::cell::Cell<Option<(usize, u64)>>,
    Option<usize>,
    u64,
    u64,
    u64,
    [u32; OWNER_SIGHT_EPOCH_SLOTS],
);

impl Default for Units {
    fn default() -> Self {
        Self(
            Arc::new(IdMap::default()),
            BTreeSet::new(),
            0,
            0,
            0,
            std::cell::RefCell::new(None),
            0,
            std::cell::Cell::new(None),
            std::cell::Cell::new(None),
            None,
            0,
            0,
            next_units_sight_gen(),
            [0; OWNER_SIGHT_EPOCH_SLOTS],
        )
    }
}

impl Clone for Units {
    fn clone(&self) -> Self {
        // A game clone starts a new branch. The immutable map and owner-id
        // index are shared, while the write set belongs only to this branch.
        Self(
            Arc::clone(&self.0),
            BTreeSet::new(),
            self.2,
            self.3,
            self.4,
            std::cell::RefCell::new(self.5.borrow().clone()),
            self.6,
            std::cell::Cell::new(self.7.get()),
            std::cell::Cell::new(self.8.get()),
            self.9,
            self.10,
            self.11,
            self.12,
            self.13,
        )
    }
}

impl Units {
    #[inline]
    pub(super) fn from_shared_map(map: IdMap<Arc<Unit>>) -> Self {
        Self(
            Arc::new(map),
            BTreeSet::new(),
            0,
            0,
            0,
            std::cell::RefCell::new(None),
            0,
            std::cell::Cell::new(None),
            std::cell::Cell::new(None),
            None,
            0,
            0,
            next_units_sight_gen(),
            [0; OWNER_SIGHT_EPOCH_SLOTS],
        )
    }

    #[inline]
    fn bump_owner_sight(&mut self, owner: usize) {
        if owner < OWNER_SIGHT_EPOCH_SLOTS {
            let next = self.13[owner].wrapping_add(1);
            if next <= OWNER_SIGHT_LOCAL_MAX {
                self.13[owner] = next;
            } else {
                self.13[owner] = 0;
                self.12 = next_units_sight_gen();
            }
        } else {
            self.12 = next_units_sight_gen();
        }
    }

    /// Bump all cache epochs before exposing a mutable unit or whole roster.
    #[inline]
    fn mark_mutated(&mut self) {
        self.2 = self.2.wrapping_add(1);
        self.3 = self.3.wrapping_add(1);
        self.4 = self.4.wrapping_add(1);
        *self.5.get_mut() = None;
        self.6 = self.6.wrapping_add(1);
        self.7.set(None);
        self.8.set(None);
        self.9 = None;
        self.11 = self.11.wrapping_add(1);
        self.10 = self.11;
        self.12 = next_units_sight_gen();
    }

    /// Epoch guaranteed unchanged as long as every unit mutation since it was
    /// observed modified only existing units whose owner remained `pid`.
    #[inline]
    pub(super) fn foreign_epoch_for(&self, pid: usize) -> u64 {
        if self.9 == Some(pid) {
            self.10
        } else {
            self.11
        }
    }

    #[inline]
    fn vision_epoch(&self) -> u64 {
        self.2
    }

    /// Epoch bumped only when units are added, removed, cleared, transferred
    /// between owners, or exposed through an unchecked mutable accessor.
    #[inline]
    pub(super) fn roster_epoch(&self) -> u64 {
        self.3
    }

    /// Epoch bumped only when an air-patrol unit is added, removed, changed,
    /// or exposed through an unchecked mutable accessor.
    #[inline]
    pub(super) fn patrol_epoch(&self) -> u64 {
        self.4
    }

    /// Epoch bumped only when a unit's sight-relevant fields (`owner`, `kind`,
    /// `pos`, `air_patrol_pos`, or `promotions`) may have changed.
    #[inline]
    pub(super) fn sight_epoch(&self) -> u64 {
        self.6
    }

    /// Epoch bumped only when a unit owned by `pid` (or the whole roster via
    /// an unchecked mutable borrow) may have changed its sight-relevant fields.
    #[inline]
    pub(super) fn owner_sight_epoch(&self, pid: usize) -> u64 {
        if pid < OWNER_SIGHT_EPOCH_SLOTS {
            (self.12 << 24) | u64::from(self.13[pid])
        } else {
            (self.12 << 24) | (self.6 & u64::from(OWNER_SIGHT_LOCAL_MAX))
        }
    }

    /// Mutate one unit in place, bumping `vision_epoch` unconditionally and
    /// bumping `roster_epoch` / `patrol_epoch` / `sight_epoch` only when their
    /// respective fields actually changed.
    #[inline]
    pub(super) fn update_in_place<R>(
        &mut self,
        id: &u32,
        f: impl FnOnce(&mut Unit) -> R,
    ) -> Option<R> {
        if !self.0.contains_key(id) {
            return None;
        }
        self.1.insert(*id);
        self.2 = self.2.wrapping_add(1);
        let unit = Arc::make_mut(Arc::make_mut(&mut self.0).get_mut(id)?);
        let old_owner = unit.owner;
        let old_patrol = (unit.air_patrol, unit.air_patrol_pos);
        let old_sight = (unit.kind, unit.pos, unit.promotions.len());
        let old_promo_sum: u64 = if unit.promotions.is_empty() {
            0
        } else {
            unit.promotions
                .iter()
                .map(|p| u64::from(p.id()).wrapping_add(1))
                .sum()
        };
        let out = f(unit);
        let owner_changed = unit.owner != old_owner;
        if owner_changed {
            self.3 = self.3.wrapping_add(1);
            *self.5.get_mut() = None;
            self.9 = None;
            self.11 = self.11.wrapping_add(1);
            self.10 = self.11;
        } else if self.9 != Some(old_owner) {
            self.9 = Some(old_owner);
            self.10 = self.11;
            self.11 = self.11.wrapping_add(1);
        }
        if owner_changed || unit.kind != old_sight.0 {
            self.7.set(None);
            self.8.set(None);
        }
        let patrol_changed = (unit.air_patrol, unit.air_patrol_pos) != old_patrol;
        if patrol_changed {
            self.4 = self.4.wrapping_add(1);
        }
        let sight_changed = owner_changed
            || unit.air_patrol_pos != old_patrol.1
            || (unit.kind, unit.pos, unit.promotions.len()) != old_sight
            || (!unit.promotions.is_empty()
                && unit
                    .promotions
                    .iter()
                    .map(|p| u64::from(p.id()).wrapping_add(1))
                    .sum::<u64>()
                    != old_promo_sum);
        if sight_changed {
            self.6 = self.6.wrapping_add(1);
            let new_owner = unit.owner;
            self.bump_owner_sight(old_owner);
            if owner_changed {
                self.bump_owner_sight(new_owner);
            }
        }
        Some(out)
    }

    /// Shared per-owner ascending unit-id table, cached on the roster until
    /// `roster_epoch` changes.
    #[inline]
    pub(super) fn by_owner_arc(&self) -> Arc<Vec<Vec<u32>>> {
        if let Some(by_owner) = self.5.borrow().as_ref() {
            return Arc::clone(by_owner);
        }
        let mut by_owner: Vec<Vec<u32>> = Vec::new();
        for unit in self.0.values() {
            if unit.owner >= by_owner.len() {
                by_owner.resize_with(unit.owner + 1, Vec::new);
            }
            by_owner[unit.owner].push(unit.id);
        }
        let shared = Arc::new(by_owner);
        *self.5.borrow_mut() = Some(Arc::clone(&shared));
        shared
    }

    /// Borrow `pid`'s cached ascending unit-id slice without bumping the `Arc`
    /// refcount when the per-owner index is already populated.
    #[inline]
    pub(crate) fn with_owner_ids<R>(&self, pid: usize, f: impl FnOnce(&[u32]) -> R) -> R {
        if self.5.borrow().is_none() {
            let mut by_owner: Vec<Vec<u32>> = Vec::new();
            for unit in self.0.values() {
                if unit.owner >= by_owner.len() {
                    by_owner.resize_with(unit.owner + 1, Vec::new);
                }
                by_owner[unit.owner].push(unit.id);
            }
            *self.5.borrow_mut() = Some(Arc::new(by_owner));
        }
        let borrow = self.5.borrow();
        let slice = borrow
            .as_ref()
            .and_then(|v| v.get(pid))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        f(slice)
    }

    /// Ascending unit ids owned by `pid`, cached on the roster until
    /// `roster_epoch` changes.
    #[inline]
    pub(super) fn ids_for_owner(&self, pid: usize) -> Vec<u32> {
        let by_owner = self.by_owner_arc();
        by_owner.get(pid).cloned().unwrap_or_default()
    }

    /// Bitmask of owners holding at least one support-class unit (bits 0..63
    /// for owners 0..63, bit 63 set if any owner >= 63 holds one).
    #[inline]
    pub(super) fn support_owners_mask(&self, rules: &Rules) -> u64 {
        let rules_addr = std::ptr::from_ref(rules) as usize;
        if let Some((cached_addr, mask)) = self.7.get() {
            if cached_addr == rules_addr {
                return mask;
            }
        }
        let vis = UnitVisionTable::get(rules);
        let mut mask = 0u64;
        for unit in self.0.values() {
            if vis.is_support(unit.kind) {
                if unit.owner < 63 {
                    mask |= 1u64 << unit.owner;
                } else {
                    mask |= 1u64 << 63;
                }
            }
        }
        self.7.set(Some((rules_addr, mask)));
        mask
    }

    /// Bitmask of owners holding at least one unit with a positive
    /// `adjacent_combat_bonus` (bits 0..63 for owners 0..63, bit 63 set if any
    /// owner >= 63 holds one). Cached until unit roster/owner/kind changes.
    #[inline]
    pub(super) fn adj_combat_owners_mask(&self, rules: &Rules, adj_units: &[(Name, f64)]) -> u64 {
        let rules_addr = std::ptr::from_ref(rules) as usize;
        if let Some((cached_addr, mask)) = self.8.get() {
            if cached_addr == rules_addr {
                return mask;
            }
        }
        let mut mask = 0u64;
        for unit in self.0.values() {
            if adj_units.iter().any(|&(k, _)| k == unit.kind) {
                if unit.owner < 63 {
                    mask |= 1u64 << unit.owner;
                } else {
                    mask |= 1u64 << 63;
                }
            }
        }
        self.8.set(Some((rules_addr, mask)));
        mask
    }

    /// Borrow one unit from the immutable snapshot.
    #[inline]
    pub fn get(&self, id: &u32) -> Option<&Unit> {
        self.0.get(id).map(Arc::as_ref)
    }

    /// [`Self::get`] as the shared value itself, for a reader that keeps it
    /// to tell later whether the unit was written (see `KeptThreatReach`).
    #[inline]
    pub(crate) fn get_shared(&self, id: &u32) -> Option<&Arc<Unit>> {
        self.0.get(id)
    }

    /// Enter the branch delta for one unit.  The map is copied at most once,
    /// and the unit value is copied only when this branch is the first writer
    /// for that id.
    #[inline]
    pub fn get_mut(&mut self, id: &u32) -> Option<&mut Unit> {
        if self.0.contains_key(id) {
            self.1.insert(*id);
            self.mark_mutated();
        }
        Arc::make_mut(&mut self.0).get_mut(id).map(Arc::make_mut)
    }

    #[inline]
    pub fn contains_key(&self, id: &u32) -> bool {
        self.0.contains_key(id)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[inline]
    pub fn keys(&self) -> crate::idmap::Keys<'_, Arc<Unit>> {
        self.0.keys()
    }

    /// Iterate over units without exposing the internal `Arc` values.
    #[inline]
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &Unit> + ExactSizeIterator {
        self.0.values().map(Arc::as_ref)
    }

    /// Iterate over `(id, unit)` pairs without exposing the internal `Arc`
    /// values.  The map remains ordered by id, as the old `BTreeMap` field was.
    #[inline]
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&u32, &Unit)> + ExactSizeIterator {
        self.0.iter().map(|(id, unit)| (id, unit.as_ref()))
    }

    /// Mutable iteration is a branch delta for every unit visited.  Callers
    /// already asking for `iter_mut` intend to rewrite the roster, so this is
    /// deliberately explicit rather than making ordinary reads pay for it.
    pub fn values_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Unit> + ExactSizeIterator {
        self.1.extend(self.0.keys().copied());
        self.mark_mutated();
        Arc::make_mut(&mut self.0).values_mut().map(Arc::make_mut)
    }

    pub fn iter_mut(
        &mut self,
    ) -> impl DoubleEndedIterator<Item = (&u32, &mut Unit)> + ExactSizeIterator {
        self.1.extend(self.0.keys().copied());
        self.mark_mutated();
        Arc::make_mut(&mut self.0)
            .iter_mut()
            .map(|(id, unit)| (id, Arc::make_mut(unit)))
    }

    /// Insert a unit, returning the previous value just like `BTreeMap`.
    pub fn insert(&mut self, id: u32, unit: Unit) -> Option<Unit> {
        let new_patrol = unit.air_patrol;
        let new_owner = unit.owner;
        self.1.insert(id);
        self.2 = self.2.wrapping_add(1);
        self.3 = self.3.wrapping_add(1);
        *self.5.get_mut() = None;
        self.6 = self.6.wrapping_add(1);
        self.7.set(None);
        self.8.set(None);
        self.9 = None;
        self.11 = self.11.wrapping_add(1);
        self.10 = self.11;
        let prev = Arc::make_mut(&mut self.0)
            .insert(id, Arc::new(unit))
            .map(arc_into_unit);
        self.bump_owner_sight(new_owner);
        if let Some(prev_unit) = prev.as_ref() {
            if prev_unit.owner != new_owner {
                self.bump_owner_sight(prev_unit.owner);
            }
        }
        if new_patrol || prev.as_ref().is_some_and(|u| u.air_patrol) {
            self.4 = self.4.wrapping_add(1);
        }
        prev
    }

    /// Remove a unit, returning the owned value just like `BTreeMap`.
    pub fn remove(&mut self, id: &u32) -> Option<Unit> {
        self.1.insert(*id);
        self.2 = self.2.wrapping_add(1);
        self.3 = self.3.wrapping_add(1);
        *self.5.get_mut() = None;
        self.6 = self.6.wrapping_add(1);
        self.7.set(None);
        self.8.set(None);
        self.9 = None;
        self.11 = self.11.wrapping_add(1);
        self.10 = self.11;
        let prev = Arc::make_mut(&mut self.0).remove(id).map(arc_into_unit);
        if let Some(prev_unit) = prev.as_ref() {
            self.bump_owner_sight(prev_unit.owner);
        }
        if prev.as_ref().is_some_and(|u| u.air_patrol) {
            self.4 = self.4.wrapping_add(1);
        }
        prev
    }

    pub fn clear(&mut self) {
        self.1.extend(self.0.keys().copied());
        self.mark_mutated();
        Arc::make_mut(&mut self.0).clear();
    }

    /// Retain units by their immutable value.  No unit clone is needed for a
    /// predicate, which keeps cleanup passes cheap even on a shared snapshot.
    pub fn retain<F>(&mut self, mut keep: F)
    where
        F: FnMut(&u32, &Unit) -> bool,
    {
        self.1.extend(self.0.keys().copied());
        self.mark_mutated();
        Arc::make_mut(&mut self.0).retain(|id, unit| keep(id, unit));
    }

    /// Consume the roster in stable id order.  A unique snapshot unwraps all
    /// arcs; a shared snapshot clones only the values the caller requested.
    pub fn into_values(self) -> std::vec::IntoIter<Unit> {
        let values = match Arc::try_unwrap(self.0) {
            Ok(map) => map.into_values().map(arc_into_unit).collect::<Vec<_>>(),
            Err(map) => map
                .values()
                .map(|unit| (**unit).clone())
                .collect::<Vec<_>>(),
        };
        values.into_iter()
    }

    /// Take a cheap immutable snapshot for a speculative branch.  The delta
    /// returned by [`Self::delta_since`] later identifies only ids whose Arc
    /// value changed, was inserted, or was removed.
    pub fn snapshot(&self) -> UnitSnapshot {
        UnitSnapshot(Arc::clone(&self.0))
    }

    /// Return the localized unit changes since `snapshot`.
    pub fn delta_since(&self, snapshot: &UnitSnapshot) -> UnitDelta {
        if Arc::ptr_eq(&self.0, &snapshot.0) {
            return UnitDelta {
                base: snapshot.clone(),
                changed: BTreeMap::new(),
            };
        }
        let mut changed = BTreeMap::new();
        // Every mutating entry point records its id. Comparing this write set
        // keeps extraction proportional to the branch's edits instead of
        // walking the complete army after every AI turn.
        for id in &self.1 {
            let before = snapshot.0.get(id);
            let after = self.0.get(id);
            match (before, after) {
                (Some(before), Some(after)) if same_unit_arc(before, after) => {}
                (_, Some(after)) => {
                    changed.insert(*id, Some(Arc::clone(after)));
                }
                (_, None) => {
                    changed.insert(*id, None);
                }
            }
        }
        UnitDelta {
            base: snapshot.clone(),
            changed,
        }
    }
}

fn arc_into_unit(unit: Arc<Unit>) -> Unit {
    Arc::try_unwrap(unit).unwrap_or_else(|unit| (*unit).clone())
}

fn same_unit_arc(left: &Arc<Unit>, right: &Arc<Unit>) -> bool {
    Arc::ptr_eq(left, right) || left.as_ref() == right.as_ref()
}

impl std::ops::Index<&u32> for Units {
    type Output = Unit;

    #[inline]
    fn index(&self, id: &u32) -> &Unit {
        self.get(id)
            .unwrap_or_else(|| panic!("unit {id} is not present"))
    }
}

impl std::ops::IndexMut<&u32> for Units {
    #[inline]
    fn index_mut(&mut self, id: &u32) -> &mut Unit {
        self.get_mut(id)
            .unwrap_or_else(|| panic!("unit {id} is not present"))
    }
}

impl<'a> IntoIterator for &'a Units {
    type Item = (&'a u32, &'a Unit);
    type IntoIter = std::iter::Map<
        crate::idmap::Iter<'a, Arc<Unit>>,
        fn((&'a u32, &'a Arc<Unit>)) -> (&'a u32, &'a Unit),
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(|(id, unit)| (id, unit.as_ref()))
    }
}

impl<'a> IntoIterator for &'a mut Units {
    type Item = (&'a u32, &'a mut Unit);
    type IntoIter = std::iter::Map<
        crate::idmap::IterMut<'a, Arc<Unit>>,
        fn((&'a u32, &'a mut Arc<Unit>)) -> (&'a u32, &'a mut Unit),
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.mark_mutated();
        self.1.extend(self.0.keys().copied());
        Arc::make_mut(&mut self.0)
            .iter_mut()
            .map(|(id, unit)| (id, Arc::make_mut(unit)))
    }
}

impl IntoIterator for Units {
    type Item = (u32, Unit);
    type IntoIter = std::vec::IntoIter<(u32, Unit)>;

    fn into_iter(self) -> Self::IntoIter {
        let values = match Arc::try_unwrap(self.0) {
            Ok(map) => map
                .into_iter()
                .map(|(id, unit)| (id, arc_into_unit(unit)))
                .collect::<Vec<_>>(),
            Err(map) => map
                .iter()
                .map(|(id, unit)| (*id, (**unit).clone()))
                .collect::<Vec<_>>(),
        };
        values.into_iter()
    }
}

impl FromIterator<(u32, Unit)> for Units {
    fn from_iter<I: IntoIterator<Item = (u32, Unit)>>(items: I) -> Self {
        Self(
            Arc::new(
                items
                    .into_iter()
                    .map(|(id, unit)| (id, Arc::new(unit)))
                    .collect(),
            ),
            BTreeSet::new(),
            0,
            0,
            0,
            std::cell::RefCell::new(None),
            0,
            std::cell::Cell::new(None),
            std::cell::Cell::new(None),
            None,
            0,
            0,
            next_units_sight_gen(),
            [0; OWNER_SIGHT_EPOCH_SLOTS],
        )
    }
}

impl From<BTreeMap<u32, Unit>> for Units {
    fn from(map: BTreeMap<u32, Unit>) -> Self {
        map.into_iter().collect()
    }
}

/// The world's cities, and the sight inputs folded out of them.
///
/// This is a module rather than a bare type so that `Cities::map` is private
/// to *these* lines and not merely to `game`. A private field is readable by
/// every descendant module of the one that declares it, and `game` has three
/// dozen of them; declaring the roster here means no other file in the crate
/// can reach past the accessors, whatever it is a child of.
mod city_roster {
    use super::{vision_key, Arc, City, IdMap};

    /// Every city fact the visibility derivation reads, folded once per
    /// roster state instead of once per sight ask.
    ///
    /// Three folds, because sight asks the roster three different questions.
    /// `Game::see_from_level` reads the whole world's city geometry; a seat's
    /// own borders are an unconditional sight source; and a suzerain is shown
    /// Pure per-city contribution to [`CityVisionStamps`], summed commutatively
    /// so `Cities::get_mut` can reconcile a single mutated city in O(1) (and
    /// reuse the existing `Arc<CityVisionStamps>` with zero allocation when
    /// only non-vision city fields such as food, production, or population
    /// changed).
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct CityVisionEntry {
        owner: usize,
        geom: u64,
        owned: u64,
    }

    impl CityVisionEntry {
        const CITY_GEOM_BASE: u64 = 0x6b;
        const CITY_OWNED_BASE: u64 = 0x6c;

        #[inline]
        fn of(city: &City) -> Self {
            let mut geom = vision_key(&[
                Self::CITY_GEOM_BASE,
                city.id as u64,
                city.pos.0 as i64 as u64,
                city.pos.1 as i64 as u64,
                city.encampment_pillaged as u64,
                city.districts.len() as u64,
                city.wonders.len() as u64,
            ]);
            for state in &city.defending_districts {
                geom = vision_key(&[
                    geom,
                    state.pos.0 as u64,
                    state.pos.1 as u64,
                    state.pillaged as u64,
                ]);
            }
            for (district, position) in city.districts.iter() {
                geom = vision_key(&[
                    geom,
                    district.id() as u64,
                    position.0 as i64 as u64,
                    position.1 as i64 as u64,
                ]);
            }
            let mut owned = vision_key(&[
                Self::CITY_OWNED_BASE,
                city.id as u64,
                city.pos.0 as i64 as u64,
                city.pos.1 as i64 as u64,
                city.owned_tiles.len() as u64,
            ]);
            for position in &city.owned_tiles {
                owned = vision_key(&[owned, position.0 as i64 as u64, position.1 as i64 as u64]);
            }
            Self {
                owner: city.owner,
                geom,
                owned,
            }
        }
    }

    #[derive(Clone, Copy, Default)]
    struct OwnerVisionBucket {
        count: u32,
        owned_sum: u64,
        owned_stamp: u64,
    }

    /// Every city fact a sight derivation reads, folded once. Every stamp is a
    /// pure commutative wrapping-sum function of the roster so full rebuilds
    /// and single-city incremental patches produce bit-identical signatures.
    #[derive(Clone, Default)]
    pub(super) struct CityVisionStamps {
        /// The city half of `Game::vision_geometry_stamp`: identity, centre,
        /// encampment damage and every district placement, for every city in
        /// the world regardless of owner.
        pub(super) geometry: u64,
        /// One compact signature of every city fact that any visibility
        /// derivation reads.  Unlike a mutation generation this also travels
        /// with a whole roster assignment, so a cache outside `Cities` can
        /// distinguish a replacement whose generation happens to match.
        pub(super) input: u64,
        /// Wrapping sum of per-city geometry keys.
        geom_sum: u64,
        /// Per owner: city count, wrapping sums, and precomputed stamps so
        /// `owned(owner)` is a zero-hash read.
        owners: Vec<OwnerVisionBucket>,
        /// Per-city cached entries in ascending `city.id` order for O(log C)
        /// incremental patch lookup on `Cities::get_mut`.
        per_city: Vec<(u32, CityVisionEntry)>,
    }

    impl CityVisionStamps {
        const GEOMETRY_BASE: u64 = 0x67;
        const OWNED_BASE: u64 = 0x68;
        const INPUT_BASE: u64 = 0x6a;

        /// The empty chain for one owner. An owner with no cities and an owner
        /// whose cities were all folded in must not share a value.
        #[inline]
        fn owner_seed(base: u64, owner: usize) -> u64 {
            vision_key(&[base, owner as u64])
        }

        #[inline]
        pub(super) fn owned(&self, owner: usize) -> u64 {
            match self.owners.get(owner) {
                Some(b) if b.count > 0 => b.owned_stamp,
                _ => Self::owner_seed(Self::OWNED_BASE, owner),
            }
        }

        #[inline]
        fn entry_index(&self, cid: u32) -> Option<usize> {
            self.per_city.binary_search_by_key(&cid, |&(id, _)| id).ok()
        }

        #[inline]
        fn finalize(&mut self) {
            self.geometry = vision_key(&[
                Self::GEOMETRY_BASE,
                self.per_city.len() as u64,
                self.geom_sum,
            ]);
            let mut active = 0u64;
            for b in &self.owners {
                if b.count > 0 {
                    active += 1;
                }
            }
            let mut input = vision_key(&[Self::INPUT_BASE, self.geometry, active]);
            for (owner, b) in self.owners.iter_mut().enumerate() {
                if b.count > 0 {
                    let owned = vision_key(&[
                        Self::OWNED_BASE,
                        owner as u64,
                        u64::from(b.count),
                        b.owned_sum,
                    ]);
                    b.owned_stamp = owned;
                    input = vision_key(&[input, owner as u64, owned]);
                }
            }
            self.input = input;
        }

        fn build(map: &IdMap<City>) -> Self {
            let mut stamps = Self {
                geometry: 0,
                input: 0,
                geom_sum: 0,
                owners: Vec::new(),
                per_city: Vec::with_capacity(map.len()),
            };
            for city in map.values() {
                let entry = CityVisionEntry::of(city);
                stamps.geom_sum = stamps.geom_sum.wrapping_add(entry.geom);
                if entry.owner >= stamps.owners.len() {
                    stamps
                        .owners
                        .resize(entry.owner + 1, OwnerVisionBucket::default());
                }
                let b = &mut stamps.owners[entry.owner];
                b.count += 1;
                b.owned_sum = b.owned_sum.wrapping_add(entry.owned);
                stamps.per_city.push((city.id, entry));
            }
            stamps.finalize();
            stamps
        }

        /// Reconcile a previously built stamp snapshot against a small set of
        /// mutated city IDs (`Cities::get_mut`). When none of the dirty cities
        /// changed any sight-relevant field, returns `Arc::clone(base)` with
        /// zero allocation; otherwise patches only the changed entries.
        fn reconcile(base: &Arc<Self>, dirty: &[u32], map: &IdMap<City>) -> Arc<Self> {
            if base.per_city.len() != map.len() {
                return Arc::new(Self::build(map));
            }
            let mut first_changed: Option<(usize, CityVisionEntry)> = None;
            for (i, &cid) in dirty.iter().enumerate() {
                let (Some(city), Some(slot)) = (map.get(&cid), base.entry_index(cid)) else {
                    return Arc::new(Self::build(map));
                };
                let fresh = CityVisionEntry::of(city);
                if base.per_city[slot].1 != fresh {
                    first_changed = Some((i, fresh));
                    break;
                }
            }
            let Some((start_idx, first_fresh)) = first_changed else {
                #[cfg(debug_assertions)]
                {
                    let expected = Self::build(map);
                    debug_assert_eq!(base.geometry, expected.geometry);
                    debug_assert_eq!(base.input, expected.input);
                }
                return Arc::clone(base);
            };
            let mut patched = (**base).clone();
            let apply = |stamps: &mut Self, slot: usize, fresh: CityVisionEntry| {
                let old = stamps.per_city[slot].1;
                if old == fresh {
                    return;
                }
                stamps.geom_sum = stamps
                    .geom_sum
                    .wrapping_sub(old.geom)
                    .wrapping_add(fresh.geom);
                let ob = &mut stamps.owners[old.owner];
                ob.count -= 1;
                ob.owned_sum = ob.owned_sum.wrapping_sub(old.owned);
                if fresh.owner >= stamps.owners.len() {
                    stamps
                        .owners
                        .resize(fresh.owner + 1, OwnerVisionBucket::default());
                }
                let nb = &mut stamps.owners[fresh.owner];
                nb.count += 1;
                nb.owned_sum = nb.owned_sum.wrapping_add(fresh.owned);
                stamps.per_city[slot].1 = fresh;
            };
            let first_slot = patched
                .entry_index(dirty[start_idx])
                .expect("checked above");
            apply(&mut patched, first_slot, first_fresh);
            for &cid in &dirty[start_idx + 1..] {
                let (Some(city), Some(slot)) = (map.get(&cid), patched.entry_index(cid)) else {
                    return Arc::new(Self::build(map));
                };
                let fresh = CityVisionEntry::of(city);
                apply(&mut patched, slot, fresh);
            }
            patched.finalize();
            #[cfg(debug_assertions)]
            {
                let expected = Self::build(map);
                debug_assert_eq!(patched.geometry, expected.geometry);
                debug_assert_eq!(patched.input, expected.input);
                for owner in 0..patched.owners.len().max(expected.owners.len()) {
                    debug_assert_eq!(patched.owned(owner), expected.owned(owner));
                }
            }
            Arc::new(patched)
        }
    }

    /// The world's cities, wrapped so that every route which can change one is
    /// a method on this type.
    ///
    /// Reads reach the ordered `IdMap` through `Deref`, so borrowing,
    /// iterating, indexing and looking a city up keep their ID order.
    /// **`DerefMut` is deliberately absent, and adding one
    /// would undo the whole guarantee.** Without it nothing can obtain
    /// `&mut IdMap<City>`, so the only ways to reach a `&mut City`, or
    /// to add, drop or replace one, are the inherent methods below — and each
    /// clears the memo before it hands the caller anything.
    ///
    /// A mutating map method that is not reimplemented here does not compile
    /// at all. That is what makes the invalidation exhaustive rather than
    /// remembered: `cargo check` re-enumerates the whole mutation surface of
    /// every file in the crate on every build, and a mutation route added
    /// years from now is a build error rather than a stale sight frame. Only
    /// the routes the crate actually uses are here, deliberately — `iter_mut`,
    /// `entry`, `retain`, `append`, `drain`, `split_off`, `pop_first` and
    /// `pop_last` are all absent because nothing calls them, and an untested
    /// accessor is a worse guard than a compile error. If you need one, add it
    /// here with an `invalidate()` first; never reach for `DerefMut`.
    ///
    /// The memo is a field of the roster rather than an epoch counter beside
    /// it in `VisionFrameCache`, because a counter can be desynchronized by
    /// assigning or swapping a whole roster: the counter would travel with the
    /// new cities while the memo stayed with the old. A memo that *is* part of
    /// the value cannot come apart from it, and `mem::take`, `mem::swap` and
    /// whole-field assignment are all safe for the same reason.
    ///
    /// Reading the memo needs `&Cities` and every mutable handle borrows
    /// `&mut Cities`, so the borrow checker already forbids a sight ask from
    /// observing the memo while a write to any city is outstanding.
    /// Invalidation is therefore eager — it happens when the handle is issued,
    /// before the caller has written anything — and no ask can fall between
    /// the two.
    #[derive(Default)]
    pub struct Cities {
        /// Speculative unit branches usually never change a city. Sharing the
        /// roster across those clones removes a full roster copy and all of
        /// each City's nested allocations; the mutable accessors below detach
        /// it only for a branch that really writes a city.
        map: Arc<IdMap<City>>,
        vision: std::cell::RefCell<Option<Arc<CityVisionStamps>>>,
        /// Retained snapshot + inline dirty city ids for incremental O(1)
        /// vision-stamp reconciliation across `get_mut` writes with zero heap
        /// allocation on `get_mut` or `Cities::clone`. Cleared on any
        /// structural mutation (`insert`, `remove`, `clear`, `values_mut`).
        vision_base: Option<Arc<CityVisionStamps>>,
        vision_dirty: [u32; 8],
        vision_dirty_len: u8,
        /// The cities' half of `Game::memory_world_stamp`, folded once per
        /// roster state and dropped by `invalidate()` with `vision`. A field
        /// of the roster for the reason `vision` is one: it travels with the
        /// cities it describes through any assignment or swap.
        memory: std::cell::Cell<Option<u64>>,
        /// City identity, owner and location for fog memory and AI reach.
        /// Lives with the roster so even a whole-roster swap is safe.
        locations: std::cell::Cell<Option<u64>>,
        /// Bitmask of owners holding at least one built wonder (`pid < 63` in
        /// bit `pid`; any `pid >= 63` sets bit `63`). Invalidated alongside
        /// every mutable roster access so wonderless seats skip all-city scans.
        wonder_owners: std::cell::Cell<Option<u64>>,
        /// Bitmask of owners currently holding at least one city (`pid < 63` in
        /// bit `pid`; any `pid >= 63` sets bit `63`). Cleared on every mutable
        /// roster access so peacetime ZOC skips adjacent city & district reads.
        city_owners: std::cell::Cell<Option<u64>>,
        /// Per-owner ascending city-id lists, cleared alongside `invalidate()`.
        ids_by_owner: std::cell::RefCell<Option<Arc<Vec<Vec<u32>>>>>,
        /// Per-owner Palace city id (the owner's original capital if still
        /// held, else their lowest owned city id), cleared alongside
        /// `invalidate()`.
        palace_by_owner: std::cell::RefCell<Option<Arc<Vec<Option<u32>>>>>,
        /// Dense `cid -> owner` lookup (`u16::MAX` when absent) cached until
        /// `invalidate()`; inner `None` indicates sparse/large city IDs or
        /// owners requiring fallback to `self.map.get(&cid)`.
        owner_by_id: std::cell::RefCell<Option<Option<Arc<Vec<u16>>>>>,
        /// Bumped alongside every `invalidate()`, so a caller outside this
        /// module can tell "some city was exposed mutably since I last
        /// looked" without paying for a content fold. `Game::suzerain_of`
        /// reads a governor's established city, so the per-ask suzerain-map
        /// and shared-vision-viewer caches key off this in addition to the
        /// roster epoch.
        generation: u64,
        /// Global bump on structural mutations (`insert`, `remove`, `clear`,
        /// `values_mut`, or an owner change through `get_mut`).
        global_owner_gen: u64,
        /// Per-owner generation counters (`owner < 32`) bumped on `get_mut`,
        /// allowing unrelated seats' city caches to survive own city writes.
        owner_gens: [u64; 32],
        /// Last `(cid, owner)` handed out by `get_mut`, verified on read or
        /// next `get_mut` in case `city.owner` was edited directly.
        last_mut_city: Option<(u32, usize)>,
    }

    impl Cities {
        #[inline]
        fn invalidate_non_vision(&mut self) {
            *self.memory.get_mut() = None;
            *self.locations.get_mut() = None;
            *self.wonder_owners.get_mut() = None;
            *self.city_owners.get_mut() = None;
            *self.ids_by_owner.get_mut() = None;
            *self.palace_by_owner.get_mut() = None;
            *self.owner_by_id.get_mut() = None;
            self.generation = self.generation.wrapping_add(1);
        }

        /// Drop the folded sight inputs. Every mutable accessor calls this
        /// before it returns, so a caller cannot forget it.
        #[inline]
        fn invalidate(&mut self) {
            *self.vision.get_mut() = None;
            self.vision_base = None;
            self.vision_dirty_len = 0;
            self.global_owner_gen = self.global_owner_gen.wrapping_add(1);
            self.last_mut_city = None;
            self.invalidate_non_vision();
        }

        /// Dense `cid -> owner` table (`u16::MAX` when absent), cached until
        /// `invalidate()`, or `None` if any city id >= 2048 or owner >= u16::MAX.
        #[inline]
        pub(super) fn dense_owners(&self) -> Option<Arc<Vec<u16>>> {
            if let Some(cached) = self.owner_by_id.borrow().as_ref() {
                return cached.clone();
            }
            const MAX_DENSE_CITY_ID: usize = 2048;
            let mut max_id = 0usize;
            let mut dense_ok = true;
            for city in self.map.values() {
                let id = city.id as usize;
                if id >= MAX_DENSE_CITY_ID || city.owner >= u16::MAX as usize {
                    dense_ok = false;
                    break;
                }
                if id >= max_id {
                    max_id = id + 1;
                }
            }
            let built = dense_ok.then(|| {
                let mut table = vec![u16::MAX; max_id];
                for city in self.map.values() {
                    table[city.id as usize] = city.owner as u16;
                }
                Arc::new(table)
            });
            *self.owner_by_id.borrow_mut() = Some(built.clone());
            built
        }

        /// Fast city owner lookup using the cached dense table when available.
        #[inline]
        pub(super) fn owner_of(&self, cid: u32) -> Option<usize> {
            if let Some(cached) = self.owner_by_id.borrow().as_ref() {
                return match cached.as_deref() {
                    Some(table) => table
                        .get(cid as usize)
                        .copied()
                        .filter(|&o| o != u16::MAX)
                        .map(usize::from),
                    None => self.map.get(&cid).map(|c| c.owner),
                };
            }
            match self.dense_owners().as_deref() {
                Some(table) => table
                    .get(cid as usize)
                    .copied()
                    .filter(|&o| o != u16::MAX)
                    .map(usize::from),
                None => self.map.get(&cid).map(|c| c.owner),
            }
        }

        /// The Palace city id for `pid` (original capital if held by `pid`,
        /// else lowest owned city id), cached until the city roster mutates.
        #[inline]
        pub(super) fn palace_city_id(&self, pid: usize) -> Option<u32> {
            if let Some(cached) = self.palace_by_owner.borrow().as_ref() {
                return cached.get(pid).copied().flatten();
            }
            let mut entries: Vec<Option<(bool, u32)>> = Vec::new();
            for city in self.map.values() {
                if city.owner >= entries.len() {
                    entries.resize(city.owner + 1, None);
                }
                let is_orig_cap = city.original_owner == city.owner && city.is_capital;
                match entries[city.owner] {
                    Some((true, _)) => {}
                    Some((false, cur)) => {
                        if is_orig_cap {
                            entries[city.owner] = Some((true, city.id));
                        } else if city.id < cur {
                            entries[city.owner] = Some((false, city.id));
                        }
                    }
                    None => {
                        entries[city.owner] = Some((is_orig_cap, city.id));
                    }
                }
            }
            let built: Arc<Vec<Option<u32>>> =
                Arc::new(entries.into_iter().map(|e| e.map(|(_, id)| id)).collect());
            let out = built.get(pid).copied().flatten();
            *self.palace_by_owner.borrow_mut() = Some(built);
            out
        }

        /// Ascending city ids owned by `pid`, cached on the roster until any
        /// mutable access invalidates it.
        #[inline]
        pub(super) fn ids_for_owner(&self, pid: usize) -> Vec<u32> {
            self.with_ids_for_owner(pid, <[u32]>::to_vec)
        }

        /// Borrow the cached ascending city ids owned by `pid` without copying
        /// into a fresh `Vec` or bumping the `Arc` refcount on hits. Nested
        /// shared calls inside `f` remain safe because `ids_by_owner` is
        /// populated before taking the shared `RefCell` borrow.
        #[inline]
        pub(crate) fn with_ids_for_owner<R>(&self, pid: usize, f: impl FnOnce(&[u32]) -> R) -> R {
            if self.ids_by_owner.borrow().is_none() {
                let mut by_owner: Vec<Vec<u32>> = Vec::new();
                for city in self.map.values() {
                    if city.owner >= by_owner.len() {
                        by_owner.resize_with(city.owner + 1, Vec::new);
                    }
                    by_owner[city.owner].push(city.id);
                }
                *self.ids_by_owner.borrow_mut() = Some(Arc::new(by_owner));
            }
            let borrow = self.ids_by_owner.borrow();
            let slice = borrow
                .as_ref()
                .and_then(|v| v.get(pid))
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            f(slice)
        }

        /// See the `generation` field doc: a cheap "did any city change"
        /// signal for caches this module does not otherwise know about.
        #[inline]
        pub(super) fn generation(&self) -> u64 {
            self.generation
        }

        /// Per-owner city generation counter: stays unchanged when only
        /// another owner's existing city is mutated via `get_mut`, while
        /// bumping on any structural mutation, owner transfer, or mutation to
        /// a city owned by `owner`.
        #[inline]
        pub(super) fn owner_generation(&self, owner: usize) -> u64 {
            if let Some((prev_cid, prev_owner)) = self.last_mut_city {
                if self.map.get(&prev_cid).map(|c| c.owner) != Some(prev_owner) {
                    return self.generation;
                }
            }
            if owner < self.owner_gens.len() {
                self.global_owner_gen.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    ^ self.owner_gens[owner].wrapping_mul(0x517C_C1B7_2722_0A95)
            } else {
                self.generation
            }
        }

        /// Whether `pid` currently owns any city with at least one completed
        /// world wonder. Cached in a single `u64` mask on the roster.
        #[inline]
        pub(crate) fn player_has_any_wonder(&self, pid: usize) -> bool {
            let mask = match self.wonder_owners.get() {
                Some(mask) => mask,
                None => {
                    let mut mask = 0u64;
                    for city in self.map.values() {
                        if !city.wonders.is_empty() {
                            let bit = if city.owner < 63 { city.owner } else { 63 };
                            mask |= 1u64 << bit;
                        }
                    }
                    self.wonder_owners.set(Some(mask));
                    mask
                }
            };
            let bit = if pid < 63 { pid } else { 63 };
            (mask & (1u64 << bit)) != 0
        }

        /// Bitmask of owners currently holding at least one city (`pid < 63` in
        /// bit `pid`; any `pid >= 63` sets bit `63`), cached until roster mutation.
        #[inline]
        pub(super) fn owners_mask(&self) -> u64 {
            if let Some(mask) = self.city_owners.get() {
                return mask;
            }
            let mut mask = 0u64;
            for city in self.map.values() {
                let bit = if city.owner < 63 { city.owner } else { 63 };
                mask |= 1u64 << bit;
            }
            self.city_owners.set(Some(mask));
            mask
        }

        #[inline]
        fn build_or_reconcile_vision(&self) -> Arc<CityVisionStamps> {
            let dirty_len = self.vision_dirty_len as usize;
            if let Some(base) = self.vision_base.as_ref() {
                if dirty_len > 0 {
                    return CityVisionStamps::reconcile(
                        base,
                        &self.vision_dirty[..dirty_len],
                        &self.map,
                    );
                }
            }
            Arc::new(CityVisionStamps::build(&self.map))
        }

        /// The folded city inputs to sight, rebuilt only after a mutation.
        ///
        /// The cached `Arc` is cloned out before the build so the shared
        /// borrow is released first; the fold reads only `self.map` and can
        /// therefore never re-enter this cell.
        pub(super) fn vision_stamps(&self) -> Arc<CityVisionStamps> {
            let cached = self.vision.borrow().clone();
            cached.unwrap_or_else(|| {
                let stamps = self.build_or_reconcile_vision();
                *self.vision.borrow_mut() = Some(Arc::clone(&stamps));
                stamps
            })
        }

        /// Borrow the cached `CityVisionStamps` in place without cloning and
        /// dropping the `Arc`.
        #[inline]
        pub(super) fn with_vision_stamps<R>(&self, f: impl FnOnce(&CityVisionStamps) -> R) -> R {
            if self.vision.borrow().is_none() {
                let stamps = self.build_or_reconcile_vision();
                *self.vision.borrow_mut() = Some(stamps);
            }
            let borrow = self.vision.borrow();
            f(borrow.as_deref().expect("vision stamps populated"))
        }

        /// Read `vision_stamps().geometry` without cloning and dropping the `Arc`.
        #[inline]
        pub(super) fn vision_geometry(&self) -> u64 {
            if let Some(stamps) = self.vision.borrow().as_deref() {
                return stamps.geometry;
            }
            let stamps = self.build_or_reconcile_vision();
            let geometry = stamps.geometry;
            *self.vision.borrow_mut() = Some(stamps);
            geometry
        }

        /// `fold` over the roster, kept until a city is next exposed mutably.
        /// `fold` must read nothing but the cities it is handed: what it
        /// returns is the answer for this roster state, whoever asks.
        pub(super) fn memory_stamp(&self, fold: impl FnOnce(&IdMap<City>) -> u64) -> u64 {
            if let Some(stamp) = self.memory.get() {
                return stamp;
            }
            let stamp = fold(&self.map);
            self.memory.set(Some(stamp));
            stamp
        }

        /// One fold until any city can change, including through a mutable
        /// iterator. A speculative branch starts with its parent's answer.
        #[inline]
        pub(crate) fn location_stamp(&self) -> u64 {
            if let Some(stamp) = self.locations.get() {
                return stamp;
            }
            let stamp = super::vision_key_iter(self.map.values().flat_map(|city| {
                [
                    u64::from(city.id),
                    city.owner as u64,
                    city.pos.0 as u64,
                    city.pos.1 as u64,
                ]
            }));
            self.locations.set(Some(stamp));
            stamp
        }

        #[cfg(test)]
        pub(crate) fn cached_location_stamp(&self) -> Option<u64> {
            self.locations.get()
        }

        /// Whether the folded sight inputs are currently installed. Only the
        /// visibility tests read this; it is how they assert that a border
        /// change actually evicted the memo rather than merely producing a
        /// different answer.
        #[cfg(test)]
        pub(super) fn vision_stamps_cached(&self) -> bool {
            self.vision.borrow().is_some()
        }

        #[inline]
        pub fn get_mut(&mut self, id: &u32) -> Option<&mut City> {
            if let Some((prev_cid, prev_owner)) = self.last_mut_city.take() {
                if self.map.get(&prev_cid).map(|c| c.owner) != Some(prev_owner) {
                    self.global_owner_gen = self.global_owner_gen.wrapping_add(1);
                }
            }
            if let Some(owner) = self.map.get(id).map(|c| c.owner) {
                if owner < self.owner_gens.len() {
                    self.owner_gens[owner] = self.owner_gens[owner].wrapping_add(1);
                    self.last_mut_city = Some((*id, owner));
                } else {
                    self.global_owner_gen = self.global_owner_gen.wrapping_add(1);
                }
            }
            if let Some(current) = self.vision.get_mut().take() {
                self.vision_base = Some(current);
                self.vision_dirty_len = 0;
            }
            if self.vision_base.is_some() {
                let len = self.vision_dirty_len as usize;
                let cid = *id;
                if !self.vision_dirty[..len].contains(&cid) {
                    if len < self.vision_dirty.len() {
                        self.vision_dirty[len] = cid;
                        self.vision_dirty_len = (len + 1) as u8;
                    } else {
                        self.vision_base = None;
                        self.vision_dirty_len = 0;
                    }
                }
            }
            self.invalidate_non_vision();
            Arc::make_mut(&mut self.map).get_mut(id)
        }

        pub fn values_mut(&mut self) -> crate::idmap::ValuesMut<'_, City> {
            self.invalidate();
            Arc::make_mut(&mut self.map).values_mut()
        }

        pub fn insert(&mut self, id: u32, city: City) -> Option<City> {
            self.invalidate();
            Arc::make_mut(&mut self.map).insert(id, city)
        }

        pub fn remove(&mut self, id: &u32) -> Option<City> {
            self.invalidate();
            Arc::make_mut(&mut self.map).remove(id)
        }

        pub fn clear(&mut self) {
            self.invalidate();
            // A decision view starts with the world's roster and replaces it
            // with the cities the seat knows. Detaching with make_mut would
            // clone every city just to drop it. Keep a unique map's buffers.
            if let Some(map) = Arc::get_mut(&mut self.map) {
                map.clear();
            } else {
                self.map = Arc::default();
            }
        }

        pub fn into_values(self) -> crate::idmap::IntoValues<City> {
            match Arc::try_unwrap(self.map) {
                Ok(map) => map.into_values(),
                Err(shared) => shared.as_ref().clone().into_values(),
            }
        }
    }

    impl Clone for Cities {
        /// A clone inherits the memo, which describes exactly the roster being
        /// cloned with it. The two cells are independent from then on, so a
        /// branch that moves a border restamps only its own copy — the same
        /// reasoning `VisionFrameCache::clone` records for the sight frames.
        fn clone(&self) -> Self {
            let vision = self.vision.borrow().clone();
            let (vision_base, vision_dirty, vision_dirty_len) = if vision.is_some() {
                (None, [0u32; 8], 0)
            } else {
                (
                    self.vision_base.clone(),
                    self.vision_dirty,
                    self.vision_dirty_len,
                )
            };
            Self {
                map: Arc::clone(&self.map),
                vision: std::cell::RefCell::new(vision),
                vision_base,
                vision_dirty,
                vision_dirty_len,
                memory: std::cell::Cell::new(self.memory.get()),
                locations: std::cell::Cell::new(self.locations.get()),
                wonder_owners: std::cell::Cell::new(self.wonder_owners.get()),
                city_owners: std::cell::Cell::new(self.city_owners.get()),
                ids_by_owner: std::cell::RefCell::new(self.ids_by_owner.borrow().clone()),
                palace_by_owner: std::cell::RefCell::new(self.palace_by_owner.borrow().clone()),
                owner_by_id: std::cell::RefCell::new(self.owner_by_id.borrow().clone()),
                generation: self.generation,
                global_owner_gen: self.global_owner_gen,
                owner_gens: self.owner_gens,
                last_mut_city: self.last_mut_city,
            }
        }
    }

    impl std::ops::Deref for Cities {
        type Target = IdMap<City>;

        #[inline]
        fn deref(&self) -> &Self::Target {
            &self.map
        }
    }

    impl<'a> IntoIterator for &'a Cities {
        type Item = (&'a u32, &'a City);
        type IntoIter = crate::idmap::Iter<'a, City>;

        #[inline]
        fn into_iter(self) -> Self::IntoIter {
            self.map.iter()
        }
    }

    impl FromIterator<(u32, City)> for Cities {
        fn from_iter<I: IntoIterator<Item = (u32, City)>>(items: I) -> Self {
            Self {
                map: Arc::new(items.into_iter().collect()),
                vision: std::cell::RefCell::new(None),
                vision_base: None,
                vision_dirty: [0u32; 8],
                vision_dirty_len: 0,
                memory: std::cell::Cell::new(None),
                locations: std::cell::Cell::new(None),
                wonder_owners: std::cell::Cell::new(None),
                city_owners: std::cell::Cell::new(None),
                ids_by_owner: std::cell::RefCell::new(None),
                palace_by_owner: std::cell::RefCell::new(None),
                owner_by_id: std::cell::RefCell::new(None),
                generation: 0,
                global_owner_gen: 0,
                owner_gens: [0; 32],
                last_mut_city: None,
            }
        }
    }
}

pub use city_roster::Cities;

/// An immutable unit roster captured before a speculative branch runs.
#[derive(Clone)]
pub struct UnitSnapshot(Arc<IdMap<Arc<Unit>>>);

impl Default for UnitSnapshot {
    fn default() -> Self {
        Self(Arc::new(IdMap::new()))
    }
}

impl UnitSnapshot {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, id: &u32) -> Option<&Unit> {
        self.0.get(id).map(Arc::as_ref)
    }
}

/// Unit-only changes made by one speculative branch.  It is intentionally
/// separate from the action log: the log is the authoritative replay, while
/// this compact side channel tells the commit phase which unit ids can be in
/// conflict without diffing the whole world.
#[derive(Clone, Default)]
pub struct UnitDelta {
    base: UnitSnapshot,
    changed: BTreeMap<u32, Option<Arc<Unit>>>,
}

impl UnitDelta {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty()
    }

    pub fn len(&self) -> usize {
        self.changed.len()
    }

    pub fn changed_ids(&self) -> impl Iterator<Item = &u32> {
        self.changed.keys()
    }

    /// Unit ids whose planning snapshot no longer matches the live world.
    /// Only the changed ids are visited, so a city-only or diplomacy-only
    /// action never turns conflict detection into a full-army scan.
    pub fn conflicts_with(&self, current: &Units) -> Vec<u32> {
        self.changed
            .keys()
            .filter(|id| {
                let before = self.base.0.get(id);
                let now = current.0.get(id);
                match (before, now) {
                    (Some(before), Some(now)) => !same_unit_arc(before, now),
                    (None, None) => false,
                    _ => true,
                }
            })
            .copied()
            .collect()
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct SpyMission {
    pub kind: String,
    pub city: u32,
    pub target: Pos,
    pub started: u32,
    pub ends: u32,
}

/// Spies are city-based agents rather than map units. `ready_turn` covers
/// travel, establishment, and temporary captivity; active operations live in
/// `mission`, while Gain Sources remains tied to one foreign city.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Spy {
    pub id: u32,
    pub owner: usize,
    pub level: i64,
    #[serde(default)]
    pub promotions: BTreeSet<String>,
    #[serde(default)]
    pub city: Option<u32>,
    #[serde(default)]
    pub ready_turn: u32,
    #[serde(default)]
    pub mission: Option<SpyMission>,
    #[serde(default)]
    pub sources_city: Option<u32>,
    #[serde(default)]
    pub sources_until: u32,
    #[serde(default)]
    pub captured_by: Option<usize>,
}

/// A player's completed districts as the district discount counts them.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug, Default)]
pub struct DistrictTally {
    /// Completed districts of the specialty families unlocked at the time.
    pub completed: u16,
    /// Completed districts by family.
    pub families: Vec<(Name, u16)>,
}

fn is_zero_u16(count: &u16) -> bool {
    *count == 0
}

/// The host's own verdict on a mirrored unit's upgrade — the loose and strict
/// `UnitManager.CanStartCommand(unit, UNITCOMMAND_UPGRADE, …)` reads the
/// shipped `Base/Assets/UI/Panels/UnitPanel.lua:468-483` makes, with
/// `Unit:GetUpgradeCost()` as the bill. Simulator games never fill one.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug, Default)]
pub struct HostUnitUpgrade {
    /// The successor the host names (`UnitCommandResults.UNIT_TYPE`), as the
    /// CIVVIS unit; `None` when it named a type CIVVIS does not model.
    #[serde(default)]
    pub to: Option<Name>,
    /// The Gold the host would charge, as `GetUpgradeCost()` quotes it.
    #[serde(default)]
    pub cost: Option<f64>,
    /// Complete strategic-resource bill from `GetUpgradeResourceCost()`.
    #[serde(default)]
    pub resources: Option<HostUnitUpgradeResource>,
    /// The first `FAILURE_REASONS` entry when a successor exists and the
    /// command cannot start this turn. `Some` is final: the order would be
    /// refused on arrival.
    #[serde(default)]
    pub blocked: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct HostUnitUpgradeResource {
    /// None only when the host positively reports no material and a zero bill.
    pub resource: Option<Name>,
    pub cost: f64,
}

/// What an authoritative host said about one of the mirrored seat's units
/// that the board used to derive from its own rules (docs/FIDELITY.md, "The
/// one-to-one map", item 9). Keyed by CIVVIS unit id; empty in a native game,
/// and every reader falls back to the board's own rule when its key is absent.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug, Default)]
pub struct HostUnitFacts {
    /// Stable Civilization VI unit id, when these facts came from the live
    /// mirror. The board id is reassigned when the live bridge rebuilds its
    /// planning board, so bounded host observations must key themselves by
    /// this identity instead of by the transient CIVVIS id.
    #[serde(default)]
    pub civ6_id: Option<i64>,
    /// Firaxis Rock Band activation highlights, in axial coordinates. An empty
    /// set means no host-legal concert destination; None keeps model behavior
    /// for headless games and older or unreadable exports.
    #[serde(default)]
    pub concert_plots: Option<BTreeSet<Pos>>,
    /// `GetRockBand():GetRockBandLevel()` from UnitPanel_Expansion2.lua:42.
    /// Generic experience level remains the promotion-entitlement reading.
    #[serde(default)]
    pub rock_band_level: Option<i32>,
    #[serde(default)]
    pub upgrade: Option<HostUnitUpgrade>,
    /// `UnitManager.GetUnitMaintenance` (or the Corps/Army accessor) for the
    /// unit's type, before the player's per-unit discount —
    /// `Screens/ReportScreen.lua:314-338`.
    #[serde(default)]
    pub maintenance: Option<f64>,
    /// `Unit:GetReligiousStrength()`, the panel's own stat (`UnitPanel.lua:2257`).
    /// Carried for diagnostics: like the exported `combat`, it is the unit's
    /// displayed figure, and the board's pressure model stacks its own
    /// situational terms on the ruleset base rather than on this.
    #[serde(default)]
    pub religious_strength: Option<f64>,
    /// `Unit:GetMaxMoves()` (`UnitPanel.lua:2242`): the fresh-turn allowance
    /// with every host effect applied.
    #[serde(default)]
    pub max_moves: Option<f64>,
    /// `UnitManager.GetActivityType` as the shipped `WorldTracker.lua:544`
    /// names it: `sleep`, `hold`, `operation` or `awake`.
    #[serde(default)]
    pub activity: Option<String>,
    /// Turn, axial position and type of a ready garrison where the native host
    /// explicitly refused Fortify. Only applies before this unit moves or acts.
    #[serde(default)]
    pub fortify_denied_at: Option<(u32, Pos, Name)>,
    /// A Spy's running operation (`Unit:GetSpyOperation()`,
    /// `EspionageOverview.lua:659`) as the CIVVIS mission kind, and the turn
    /// it ends (`GetSpyOperationEndTurn`).
    #[serde(default)]
    pub spy_operation: Option<String>,
    #[serde(default)]
    pub spy_operation_ends: Option<u32>,
    /// The operations the host would let an idle Spy start from the city it
    /// stands in (`EspionageChooser.lua:196-213`), as CIVVIS mission kinds.
    /// `Some` only with entries; a Spy on an operation or outside a city has
    /// none and the board's menu stands.
    #[serde(default)]
    pub spy_missions: Option<BTreeSet<String>>,
    /// Beside `spy_missions`: each offered mission's target plot (the
    /// district the host aims it at, else the city) and the host's odds,
    /// keyed by CIVVIS mission kind. `Some` only with entries.
    #[serde(default)]
    pub spy_targets: Option<BTreeMap<String, HostSpyTarget>>,
    /// A Spy's promotion menu as the host offers it: the stock promotion
    /// popup's `CanStartCommand(unit, PROMOTE, true, true)` list
    /// (`UnitPromotionPopup.lua:81-82`), as CIVVIS promotion names. `Some`
    /// and empty is an observed lack of choices; `None` is no reading. A
    /// levelled Spy reads host level 1 until its choice is made, so this menu
    /// is the only witness that a promotion is owed.
    #[serde(default)]
    pub spy_promotions: Option<BTreeSet<Name>>,
}

/// One host-offered Spy mission: the plot it aims at and the host's odds
/// (`UnitManager.GetResultProbability`: `success` = the two
/// `ESPIONAGE_SUCCESS_*` rows, `fail` = the two `ESPIONAGE_FAIL_*` rows; the
/// rest is capture or death). `None` odds when the host gave none.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug, Default)]
pub struct HostSpyTarget {
    pub pos: Pos,
    /// The turn this offer was observed. A simulated future turn must
    /// price the operation again even if the mirror still holds the menu.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_turn: Option<u32>,
    /// Turns to complete, including speed and discounts (EspionagePopup.lua:72).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns: Option<u32>,
    #[serde(default)]
    pub success: Option<f64>,
    #[serde(default)]
    pub fail: Option<f64>,
}

/// The treasury's Gold bill by source — `PlayerTreasury:GetUnitMaintenance`,
/// `GetBuildingMaintenance` and `GetDistrictMaintenance`, the top panel's own
/// breakdown (`ToolTipHelper_PlayerYields.lua:22-26`). Keyed by seat on
/// [`Game::host_maintenance`]; a native game has none and bills itself.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug, Default)]
pub struct HostMaintenance {
    #[serde(default)]
    pub units: Option<f64>,
    #[serde(default)]
    pub buildings: Option<f64>,
    #[serde(default)]
    pub districts: Option<f64>,
}

/// The four location classes used for passive unit healing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HealingLocation {
    District,
    FriendlyTerritory,
    NeutralTerritory,
    EnemyTerritory,
}

impl HealingLocation {
    pub fn rate(self) -> i32 {
        match self {
            HealingLocation::District => 20,
            HealingLocation::FriendlyTerritory => 15,
            HealingLocation::NeutralTerritory => 10,
            HealingLocation::EnemyTerritory => 5,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(untagged)]
pub enum Item {
    Formation {
        unit: Name,
        /// 1 = Corps/Fleet, 2 = Army/Armada.
        formation: u8,
    },
    Unit {
        unit: Name,
    },
    Building {
        building: Name,
    },
    District {
        district: Name,
        pos: Pos,
    },
    Wonder {
        wonder: Name,
        pos: Pos,
    },
    /// Restores either a pillaged district base (`repair = "district"`) or
    /// one pillaged building on that district tile.
    Repair {
        repair: Name,
        pos: Pos,
    },
    Project {
        project: Name,
    },
    /// Monopolies & Corporations city project. The resource identifies the
    /// Corporation brand; each Corporation can manufacture five Products.
    Product {
        product: Name,
    },
}

/// [`Item`], reduced to exactly what [`Game::production_block_key`] hashes
/// into a string — the `pos` an `Item::District`, `Item::Wonder` or
/// `Item::Repair` carries never enters the key. `Name` is `Copy`, so this
/// type is too: building one, comparing two, or hashing one touches no
/// allocator, unlike the `String` `production_block_key` used to be the only
/// way to ask any of those questions.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) enum ProductionKey {
    Formation(Name, u8),
    Unit(Name),
    Building(Name),
    District(Name),
    Wonder(Name),
    Repair(Name),
    Project(Name),
    Product(Name),
}

impl ProductionKey {
    /// The `String` form external maps fed by the live mirror are keyed by
    /// (`blocked_production`, `blocked_purchases`, `host_buildable`,
    /// `host_purchasable`) — byte-identical to the old `production_block_key`
    /// output. Allocate only at that boundary; an internal comparison should
    /// use the key itself instead of calling this.
    fn to_block_string(self) -> String {
        match self {
            ProductionKey::Formation(unit, formation) => format!("formation:{unit}:{formation}"),
            ProductionKey::Unit(unit) => format!("unit:{unit}"),
            ProductionKey::Building(building) => format!("building:{building}"),
            ProductionKey::District(district) => format!("district:{district}"),
            ProductionKey::Wonder(wonder) => format!("wonder:{wonder}"),
            ProductionKey::Repair(repair) => format!("repair:{repair}"),
            ProductionKey::Project(project) => format!("project:{project}"),
            ProductionKey::Product(product) => format!("product:{product}"),
        }
    }
}

/// One row of the host's production menu for a city: what the engine says the
/// item costs here and how many turns it takes, from
/// `BuildQueue:GetXCost(row.Index)` and `GetTurnsLeft(hash)`. `None` where the
/// accessor did not answer. See [`Game::host_buildable`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HostMenuEntry {
    #[serde(default)]
    pub cost: Option<f64>,
    #[serde(default)]
    pub turns: Option<f64>,
}

/// One row of the host's purchase menu: the engine's own price in each
/// currency, `None` where it will not sell for that currency. See
/// [`Game::host_purchasable`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HostPurchaseEntry {
    #[serde(default)]
    pub gold: Option<f64>,
    #[serde(default)]
    pub faith: Option<f64>,
}

/// A native, currently legal plot purchase and the host's Acropolis-site test.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HostPlotPurchaseEntry {
    pub pos: Pos,
    pub gold: f64,
    #[serde(default)]
    pub can_have_acropolis: Option<bool>,
}

/// District placements owned by a city.
///
/// Older saves encoded this as `{ "campus": [q, r] }`, which made it
/// impossible to represent Civ VI's repeatable Neighborhood and Canal
/// districts.  The in-memory representation stores every placement while the
/// custom deserializer accepts both that legacy shape and the new
/// `{ "neighborhood": [[q1, r1], [q2, r2]] }` shape.
#[derive(Clone, Default)]
pub struct Districts(Vec<(Name, Vec<Pos>)>);

impl Districts {
    pub fn contains_key(&self, name: impl AsName) -> bool {
        !self.positions(name).is_empty()
    }

    /// Total district instances, rather than the number of distinct types.
    pub fn len(&self) -> usize {
        self.0.iter().map(|(_, positions)| positions.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn remove(&mut self, name: impl AsName) -> Option<Vec<Pos>> {
        let index = self
            .0
            .binary_search_by_key(&name.as_name(), |(key, _)| *key)
            .ok()?;
        Some(self.0.remove(index).1)
    }

    /// Drop a destroyed district placement, including its kind when empty.
    pub(crate) fn remove_position(&mut self, name: Name, position: Pos) {
        let Ok(index) = self.0.binary_search_by_key(&name, |(key, _)| *key) else {
            return;
        };
        self.0[index].1.retain(|candidate| *candidate != position);
        if self.0[index].1.is_empty() {
            self.0.remove(index);
        }
    }

    pub fn get(&self, name: impl AsName) -> Option<&Pos> {
        self.positions(name).first()
    }

    pub fn positions(&self, name: impl AsName) -> &[Pos] {
        // A city holds only a few district kinds. Compare their interned IDs
        // directly; a tree search orders Names by reading their text slots.
        let name = name.as_name();
        self.0
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, positions)| positions.as_slice())
            .unwrap_or(&[])
    }

    pub fn insert(&mut self, name: Name, pos: Pos) {
        // Only mutation needs lexical ordering. Keep the old BTreeMap's
        // iteration/save order and each repeated district's insertion order.
        match self.0.binary_search_by_key(&name, |(key, _)| *key) {
            Ok(index) => self.0[index].1.push(pos),
            Err(index) => self.0.insert(index, (name, vec![pos])),
        }
    }

    pub fn keys(&self) -> impl Iterator<Item = &Name> {
        self.0
            .iter()
            .flat_map(|(name, positions)| std::iter::repeat_n(name, positions.len()))
    }

    pub fn iter(&self) -> DistrictsIter<'_> {
        DistrictsIter {
            entries: self.0.iter(),
            current_name: None,
            current_positions: [].iter(),
        }
    }
}

/// Zero-allocation iterator over every `(district_name, position)` pair in a
/// city's [`Districts`] roster, in exact lexical district order and insertion
/// order per repeated district.
#[derive(Clone)]
pub struct DistrictsIter<'a> {
    entries: std::slice::Iter<'a, (Name, Vec<Pos>)>,
    current_name: Option<&'a Name>,
    current_positions: std::slice::Iter<'a, Pos>,
}

impl<'a> Iterator for DistrictsIter<'a> {
    type Item = (&'a Name, &'a Pos);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(pos) = self.current_positions.next() {
                return Some((self.current_name?, pos));
            }
            let (name, positions) = self.entries.next()?;
            self.current_name = Some(name);
            self.current_positions = positions.iter();
        }
    }
}

impl<'a> IntoIterator for &'a Districts {
    type Item = (&'a Name, &'a Pos);
    type IntoIter = DistrictsIter<'a>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod district_roster_tests;

impl Serialize for Districts {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, positions) in &self.0 {
            if positions.len() == 1 {
                map.serialize_entry(name, &positions[0])?;
            } else {
                map.serialize_entry(name, positions)?;
            }
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Districts {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum OneOrMany {
            One(Pos),
            Many(Vec<Pos>),
        }

        let encoded = BTreeMap::<String, OneOrMany>::deserialize(deserializer)?;
        Ok(Self(
            encoded
                .into_iter()
                .map(|(name, positions)| {
                    let positions = match positions {
                        OneOrMany::One(pos) => vec![pos],
                        OneOrMany::Many(positions) => positions,
                    };
                    (Name::new(&name), positions)
                })
                .collect(),
        ))
    }
}

/// A city's housing, split into the categories Civilization VI itself reports.
///
/// The field names are the host's, minus the `housing_from_` prefix, so a
/// comparison against a `state` export is a field-by-field read rather than a
/// mapping somebody has to keep in their head. `great_people`, `great_works`
/// and `starting_era` exist here with no CIVVIS term behind them on purpose:
/// the host fills them, and a category we cannot produce at all should read as
/// a zero we can see rather than as an absence nobody notices.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HousingSources {
    pub water: f64,
    pub buildings: f64,
    pub districts: f64,
    pub improvements: f64,
    pub civics: f64,
    pub great_people: f64,
    pub great_works: f64,
    pub starting_era: f64,
    /// CIVVIS terms with no host counterpart: resource industries, wall levels.
    pub other: f64,
}

impl HousingSources {
    pub fn total(&self) -> f64 {
        self.water
            + self.buildings
            + self.districts
            + self.improvements
            + self.civics
            + self.great_people
            + self.great_works
            + self.starting_era
            + self.other
    }

    /// `(name, value)` for every category, in the host's own reporting order.
    pub fn named(&self) -> [(&'static str, f64); 9] {
        [
            ("water", self.water),
            ("buildings", self.buildings),
            ("districts", self.districts),
            ("improvements", self.improvements),
            ("civics", self.civics),
            ("great_people", self.great_people),
            ("great_works", self.great_works),
            ("starting_era", self.starting_era),
            ("other", self.other),
        ]
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct City {
    pub id: u32,
    pub name: String,
    pub owner: usize,
    pub pos: Pos,
    pub pop: i32,
    pub food: f64,
    pub production: f64,
    /// Banked progress for paused builds. `production` is the active build's
    /// progress (or unassigned overflow when the queue is empty).
    #[serde(default)]
    pub production_progress: BTreeMap<String, f64>,
    /// The part of `production` that the last build left over. It helps the
    /// next one for a turn and is never passed on again. Read it through
    /// `Game::leftover_production`.
    #[serde(default)]
    pub leftover_production: f64,
    /// Strategic material already committed to paused or active unit builds,
    /// keyed by `item_progress_key`. This prevents production switching from
    /// charging twice while still charging when a build begins, as Civ VI does.
    #[serde(default)]
    pub strategic_resource_commitments: BTreeMap<String, f64>,
    pub border_culture: f64,
    /// Tiles this city's own Culture has taken, which set the price of the
    /// next one. Tiles bought, bombed or founded with do not count. See
    /// `game/border_price.rs`.
    #[serde(default)]
    pub border_tiles_grown: u32,
    pub hp: i32,
    pub buildings: Vec<Name>,
    /// Economic Great Works housed in Stock Exchange/Seaport Product slots.
    /// The resource ID is also the Product's brand/effect identity.
    #[serde(default)]
    pub products: Vec<String>,
    /// World era in which each building was completed. Era-scaling effects
    /// such as the Dar-e Mehr use this while old saves safely default to no
    /// retroactive age bonus.
    #[serde(default)]
    pub building_eras: BTreeMap<Name, usize>,
    #[serde(default)]
    pub pillaged_buildings: BTreeSet<Name>,
    /// Wonders of this city, and its `palace`, that a nuclear strike left
    /// pillaged. They stand and still count as ours, and pay nothing. Apart
    /// from `pillaged_buildings` because every reader of that looks its names
    /// up among the ordinary buildings.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub ruined: BTreeSet<Name>,
    #[serde(default)]
    pub districts: Districts,
    #[serde(default)]
    pub wonders: BTreeMap<Name, Pos>,
    pub owned_tiles: Vec<Pos>,
    pub queue: Vec<Item>,
    pub original_owner: usize,
    pub is_capital: bool,
    #[serde(default)]
    pub struck: bool,
    /// Additional city-center strikes consumed after the normal strike.
    #[serde(default)]
    pub extra_strikes_used: i32,
    /// Outer-defense pool from walls (Civ 6); -1 in old saves = derive on load.
    #[serde(default = "wall_unset")]
    pub wall_hp: i32,
    /// Encampments are independent defensible districts with their own 100 HP,
    /// wall pool, ranged strike, pillage state, and attack timer.
    #[serde(default)]
    pub encampment_hp: i32,
    #[serde(default = "wall_unset")]
    pub encampment_wall_hp: i32,
    #[serde(default)]
    pub encampment_struck: bool,
    /// Additional Encampment strikes consumed after the normal strike.
    #[serde(default)]
    pub encampment_extra_strikes_used: i32,
    #[serde(default)]
    pub encampment_last_attacked: u32,
    #[serde(default)]
    pub encampment_pillaged: bool,
    /// The City Center itself lies in ruins: it heals nothing, and its
    /// buildings stay broken, until the district is repaired. A nuclear strike
    /// does this on the host (`docs/FIDELITY.md`, "A ruined City Center").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub center_pillaged: bool,
    /// Independent state for defending districts outside the Encampment family.
    #[serde(default)]
    pub defending_districts: Vec<DefendingDistrict>,
    #[serde(default)]
    pub last_attacked: u32,
    #[serde(default)]
    pub pressure: BTreeMap<String, f64>, // religious pressure by religion
    /// Atheist/pantheon pressure. Civ VI counts it alongside the religions
    /// when dividing Citizens, so it is the reason a city with a handful of
    /// foreign Pressure does not immediately adopt that faith. It gains 50 per
    /// growth while the city has no majority religion and is never removed.
    #[serde(default = "starting_atheist_pressure")]
    pub atheist_pressure: f64,
    #[serde(default = "full_loyalty")]
    pub loyalty: f64,
    /// Loyalty pressure accumulated while this settlement is a Free City.
    /// The ledger is cleared whenever it joins a major civilization.
    #[serde(default)]
    pub free_city_pressure: BTreeMap<usize, f64>,
    /// The owner that lost this city in the unresolved conquest which just
    /// occurred. While set, the conqueror must keep, raze, or (when legal)
    /// liberate the city before taking another action.
    #[serde(default)]
    pub captured_from: Option<usize>,
    /// The faith the host names as this city's next majority, whatever its
    /// turn estimate (`religion_next`). The mirror keeps it raw so a founder
    /// can see a rival faith closing on its Holy City long before the host's
    /// conversion clock reads short. `None` on a native board.
    #[serde(default)]
    pub religion_next_seen: Option<String>,
    /// The civilization from which this city was taken in war. Unlike
    /// `captured_from`, this survives the mandatory keep decision: an
    /// occupied city keeps its -5 Loyalty pressure until the former owner is
    /// eliminated or the city is ceded/returned.
    #[serde(default)]
    pub occupied_from: Option<usize>,
    /// The population- and casus-adjusted grievance incurred when this city
    /// was occupied. A peace settlement charges the same amount again if the
    /// current owner keeps it, while returning it clears that first charge.
    /// Older saves predate the split accounting and safely omit this value.
    #[serde(default)]
    pub occupation_grievance: Option<f64>,
    /// The owner took this city in war and has held it since, treaty or not.
    /// A city won over by Loyalty, traded or freed is not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub won_in_war: bool,
    /// Turns elapsed since this city's active Nuclear Power Plant was built or
    /// last recommissioned.
    #[serde(default)]
    pub reactor_age: u32,
    /// Gold granted to both ends of each foreign route terminating here by
    /// city-bound Great Person effects such as Marco Polo and Zheng He.
    #[serde(default)]
    pub great_person_foreign_route_gold: f64,
    /// Housing, Amenities, Loyalty and the rest that Great People who retired
    /// in this city left in it.
    #[serde(default, skip_serializing_if = "crate::rules::CityKeepsakes::is_empty")]
    pub keepsakes: crate::rules::CityKeepsakes,
}

/// Public city information frozen at the moment a player last had sight of
/// the City Center. Private production and citizen state are never copied.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct RememberedCity {
    pub id: u32,
    pub name: String,
    pub owner: usize,
    pub pos: Pos,
    pub pop: i32,
    pub hp: i32,
    pub is_capital: bool,
    pub original_owner: usize,
    pub captured_from: Option<usize>,
    pub occupied_from: Option<usize>,
    pub wall_hp: i32,
    pub wall_max: i32,
    pub encampment_hp: i32,
    pub encampment_wall_hp: i32,
    pub encampment_pillaged: bool,
    /// Independent state for defending districts outside the Encampment family.
    #[serde(default)]
    pub defending_districts: Vec<DefendingDistrict>,
    pub religion: Option<String>,
    #[serde(default)]
    pub seen_turn: u32,
}

/// What one city is locally best used for, independent of what the empire is
/// trying to win. The two axes are deliberately separate: `CityRole` is the
/// local optimization and [`CityDirective::emphasis`] is the empire's
/// objective, and a directive carries both so neither silently overrides the
/// other.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CityRole {
    /// No local specialization worth naming — the governor's own evidence
    /// (districts, buildings, the item in the queue) decides alone.
    #[default]
    Balanced,
    /// The empire's workshop: the city that pays for armies, wonders and
    /// districts. Wants hammers over its own growth.
    Forge,
    /// The settler pump. Wants food while the empire is still short of its
    /// city target, because capital growth is what gates a settler.
    Breadbasket,
    /// A city whose specialty districts already earn more than its tiles do.
    /// Leans further into the yield it is already best at rather than
    /// spreading thin.
    Specialist,
    /// A frontline city under real local pressure. Wants defenses now and
    /// will not grow into a siege it cannot feed.
    Bastion,
}

impl CityRole {
    pub fn as_str(self) -> &'static str {
        match self {
            CityRole::Balanced => "balanced",
            CityRole::Forge => "forge",
            CityRole::Breadbasket => "breadbasket",
            CityRole::Specialist => "specialist",
            CityRole::Bastion => "bastion",
        }
    }
}

/// What an empire's plan asks of one of its cities this turn.
///
/// [`Player::citizen_food_bias`] is one scalar for a whole seat, so every city
/// hears the same sentence: it cannot say *this* city feeds the war and *that*
/// one races to Mars. A directive is the per-city channel. It is written by an
/// agent and never by the engine, and it is folded into
/// [`Game::citizen_strategy`] **additively** — the local evidence already
/// there keeps its full weight and the directive tilts the margin, so a plan
/// can never talk a city into starving itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CityDirective {
    /// The empire's objective expressed in the governor's own vocabulary:
    /// extra appetite per yield, added to the shipped weights.
    pub emphasis: Yields,
    /// What this city is locally for.
    pub role: CityRole,
    /// Local military pressure — hostile military strength within six tiles
    /// over the friendly strength answering it, so 0.0 is a safe rear city and
    /// 1.0 is one whose besiegers already match its defenders. Empire-wide
    /// `at_war` cannot tell those apart; this is what makes the governor
    /// militarily aware of *where* the city stands.
    pub pressure: f64,
    /// Stop asking for a growth surplus and cut the food appetite.
    ///
    /// ⚠ **Measured harmful, and it is the whole reason the first three
    /// city-strategy arms lost.** It is kept as an expressible stance rather
    /// than deleted because the engine's job is to obey a directive, not to
    /// hold an opinion about it — but nothing should set it. Isolated over 120
    /// paired maps it scores 43.8%, Elo-equivalent −44 at sign p=0.0107, and
    /// it costs the empire a fifth of its cities (2.17 against 2.74). Wanting
    /// hammers under threat is free-to-positive; *trading away growth* to get
    /// them is not, and a besieged city that stops growing does not become
    /// safer — it becomes permanently smaller.
    pub halt_growth: bool,
}

/// The priorities used by a city's automatic citizen governor.  These are
/// deliberately observable: agents and the browser can explain why a tile is
/// being worked instead of treating city yields as a hidden heuristic.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CitizenStrategy {
    pub focus: String,
    pub weights: Yields,
    /// Total food the governor tries to collect, including the city center.
    /// It always covers consumption when the owned tiles make that possible;
    /// surplus is requested only when housing and amenities support growth.
    pub food_target: f64,
}

/// The tile-level ledger behind a city's modelled yields; see
/// [`Game::city_yield_ledger`].
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct CityYieldLedger {
    /// The city centre as CIVVIS floors it before assigning citizens.
    pub center: Yields,
    /// Every worked tile and what CIVVIS's own tile model pays this city for
    /// it, before any host correction.
    pub tiles: Vec<(Pos, Yields)>,
    /// The host-to-model correction on the centre and each worked tile where
    /// the mirror derived one (`observed_tile_yield_adjustments`); empty on a
    /// native game.
    pub tile_adjustments: Vec<(Pos, Yields)>,
    /// Every assigned specialist, by district family, and what its slot pays.
    pub specialists: Vec<(String, Yields)>,
    /// Every standing district's own yields (adjacency and base), by name and
    /// position.
    pub districts: Vec<(String, Pos, Yields)>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CitizenPlan {
    pub strategy: CitizenStrategy,
    /// Tiles worked by population. The free city-center tile is not included.
    pub worked_tiles: Vec<Pos>,
    /// One district-family ID per citizen assigned to a specialist slot.
    pub specialists: Vec<String>,
}

/// One line of a district's adjacency ledger.  A district's total is the sum
/// of these, so the interface can show a player *why* a Campus is worth four
/// science instead of only that it is.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AdjacencySource {
    /// The ruleset key that paid — `mountain`, `district`, `government_plaza`
    /// — or a modifier's own name (`gaul_mine`, `adjacency_bonus`).
    pub source: String,
    /// Neighboring tiles of this kind.  Zero for a percentage modifier, which
    /// scales the rest rather than counting anything.
    pub count: usize,
    /// Percentage a modifier line adds to everything above it; 0 otherwise.
    pub percent: f64,
    /// What the line pays after Civ VI's per-source rounding.
    pub yields: Yields,
    /// The same figure before rounding.  Half-point sources bank their
    /// remainder, and a player deciding where to build wants to see it.
    pub raw: Yields,
}

fn full_loyalty() -> f64 {
    100.0
}

/// A city's first Citizen contributes 50 atheist/pantheon Pressure.
fn starting_atheist_pressure() -> f64 {
    50.0
}

fn wall_unset() -> i32 {
    -1
}

fn normal_age() -> String {
    "normal".to_string()
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct GovernorState {
    pub city: Option<u32>,
    pub assigned_turn: u32,
    /// Neutralize Governor suppresses every local effect through this turn.
    #[serde(default)]
    pub disabled_until: u32,
    #[serde(default)]
    pub promotions: BTreeSet<String>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct AllianceState {
    pub kind: String,
    pub points: f64,
    pub level: i32,
    pub ends: u32,
}

/// A bilateral diplomatic presence sent by its owner to one other leader.
///
/// Delegations and Resident Embassies are deliberately relationship state,
/// rather than a one-turn event: their visibility and attitude effects remain
/// until the relationship is broken by war.  An Embassy replaces a Delegation
/// for the same recipient, so there is at most one entry per counterpart.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct DiplomaticMission {
    /// `delegation` or `embassy`.
    pub kind: String,
    /// Lets an observation distinguish a newly established mission from one
    /// restored out of an older save without treating it as a timer.
    pub sent: u32,
}

/// One actionable conduct incident between two major civilizations.
///
/// Civ VI's Discuss panel only exposes a promise after the recipient has
/// already performed the matching action. `requestable_at` also gives a
/// refused or expired request its normal thirty-turn cadence without losing
/// the fact that the underlying conduct occurred. Until `refused_until` the
/// offender has said no, and doing it again costs Grievances.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct DiplomaticIncident {
    pub occurred: u32,
    #[serde(default)]
    pub requestable_at: u32,
    #[serde(default, skip_serializing_if = "is_unset_turn")]
    pub refused_until: u32,
}

fn is_zero_f64(value: &f64) -> bool {
    *value == 0.0
}

fn is_unset_turn(value: &u32) -> bool {
    *value == 0
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct DiplomaticDeal {
    pub id: u32,
    pub from: usize,
    pub to: usize,
    pub give_gold: f64,
    /// Recurring Gold per turn paid by `from` to `to` for the shipped
    /// 30-turn deal duration (`Base/Assets/UI/DiplomacyDealView.lua:84,940-944`,
    /// `DLC/Expansion2/UI/Replacements/DiplomacyDealView.lua:65,936-940`),
    /// the same at every game speed (`STANDARD_DEAL_TURNS`).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub give_gpt: f64,
    pub request_gold: f64,
    pub open_borders: bool,
    pub friendship: bool,
    pub peace: bool,
    pub alliance: Option<String>,
    /// The third party a Foreign Trade joint-war offer would immediately
    /// declare against when the invited partner accepts.
    #[serde(default)]
    pub joint_war_target: Option<usize>,
    /// A requested diplomatic promise, normalized to one of the stable
    /// engine IDs (`no_settling`, `no_conversion`, `no_spying`, or
    /// `no_excavating`).
    #[serde(default)]
    pub promise: Option<String>,
    /// Unlike an ordinary trade, a demand need not be mutually valuable.
    /// Refusal is a diplomatic event and therefore carries a grievance.
    #[serde(default)]
    pub demand: bool,
    pub expires: u32,
}

/// One civilization's side of a Civ VI-style trade. Lump Gold, Favor, and
/// strategic stockpile quantities, Great Works, captured Spies, and cities
/// transfer immediately; Gold per turn, luxury copies, and Open Borders last
/// for the standard 30-turn agreement.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct DealItems {
    #[serde(default)]
    pub gold: f64,
    #[serde(default)]
    pub gold_per_turn: f64,
    #[serde(default)]
    pub diplomatic_favor: f64,
    #[serde(default)]
    pub resources: BTreeMap<String, i32>,
    #[serde(default)]
    pub great_works: BTreeMap<String, i32>,
    /// Captured enemy agents returned to their original civilization.
    /// Captives remain in custody until a deal explicitly transfers them.
    #[serde(default)]
    pub captured_spies: Vec<u32>,
    /// Non-capital cities transferred permanently when the trade closes.
    #[serde(default)]
    pub cities: Vec<u32>,
    #[serde(default)]
    pub open_borders: bool,
}

impl DealItems {
    pub fn is_empty(&self) -> bool {
        self.gold == 0.0
            && self.gold_per_turn == 0.0
            && self.diplomatic_favor == 0.0
            && self.resources.values().all(|amount| *amount == 0)
            && self.great_works.values().all(|amount| *amount == 0)
            && self.captured_spies.is_empty()
            && self.cities.is_empty()
            && !self.open_borders
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct ActiveTradeDeal {
    pub id: u32,
    pub from: usize,
    pub to: usize,
    pub offer: DealItems,
    pub request: DealItems,
    pub started: u32,
    pub ends: u32,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct CongressResolution {
    pub id: String,
    pub title: String,
    pub choices: Vec<String>,
    #[serde(default)]
    pub ballots: BTreeMap<usize, (String, u32)>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct CongressSession {
    pub convened: u32,
    pub closes: u32,
    pub resolutions: Vec<CongressResolution>,
}

/// A passed regular-session resolution remains binding until the next World
/// Congress convenes. `outcome` is `A` or `B`; `target` is the selected
/// civilization, resource, district, unit class, or other proposal target.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct CongressEffect {
    pub resolution: String,
    pub outcome: String,
    pub target: String,
    pub expires: u32,
}

/// A city-capture Emergency eligible for a World Congress Special Session.
/// The proposal remains queued while another session is voting, so a valid
/// trigger cannot silently disappear merely because it happened on the same
/// turn as the regular Congress.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct EmergencyProposal {
    pub id: u32,
    pub kind: String,
    pub target: usize,
    pub city: u32,
    pub original_owner: usize,
    pub eligible: BTreeSet<usize>,
    pub requested: u32,
    /// The faith a Religious Emergency's Holy City was turned to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub religion: Option<String>,
    /// Who paid to put it to the next Special Session. It waits until somebody
    /// does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub called_by: Option<usize>,
}

/// A passed Emergency. A member's contributions are its score
/// (`EmergencyScoreSources`): 1 a turn for each military unit in the target's
/// land, 5 for an attack on a city of the target and 5 for a unit of it
/// killed; in a Religious Emergency, 1 a turn for each religious unit in the
/// land of the Holy City.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Emergency {
    pub id: u32,
    pub kind: String,
    pub target: usize,
    pub city: u32,
    pub original_owner: usize,
    pub members: BTreeSet<usize>,
    pub contributions: BTreeMap<usize, i64>,
    pub started: u32,
    pub ends: u32,
    /// The faith a Religious Emergency's Holy City was turned to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub religion: Option<String>,
    /// Turns that city has been off that faith since.
    #[serde(default, skip_serializing_if = "is_unset_turn")]
    pub turns_held: u32,
}

/// A scored World Congress competition observed from the live Civilization VI
/// host. It remains separate from [`Emergency`], which models CIVVIS's native
/// city-capture emergencies rather than a host-granted production opportunity.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct HostCompetition {
    /// Firaxis emergency type, for example `EMERGENCY_WORLD_GAMES`.
    pub kind: String,
    /// First CIVVIS turn on which the host opportunity is no longer current.
    pub ends: u32,
    /// The mirrored seat's current competition score.
    pub ours: f64,
    /// The highest score any member currently holds, including ours.
    pub leader: f64,
    /// The highest score any other member holds, which tells a tie at the top
    /// from a lead of our own. `None` where nobody else's score is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rival: Option<f64>,
}

/// One shipped `EmergencyScoreSources` row, in the vocabulary CIVVIS can
/// evaluate.
///
/// Each variant is a row rather than a category: the number is that row's
/// `ScoreAmount`, and the cadence is the one its `Description` states.
/// `LOC_EMERGENCY_SCORE_GPP_DESC` is "Generating Great People Points **Per
/// Turn**" and `LOC_EMERGENCY_SCORE_SPACEPORTS_DESC` is "**Maintaining**
/// Spaceport Districts", so both accrue every turn; a `FromProject` row pays
/// once, when the project completes.
///
/// ⚠ Two shipped rows stay unmodelled because the data does not say what they
/// measure: the two `FROM_AT_WAR` penalties do not say whether -30 and -200 are
/// charged once or every turn. Choosing a number for either would be inventing
/// a rule, which is the #2049 mistake. `CLIMATE_ACCORDS_SCORE_CO2` ("emissions
/// much lower than the biggest CO2 polluter") was the third until 2026-12-15,
/// when the live host's own scores were read for it
/// ([`CompetitionScoreSource::Co2BelowThePolluter`]).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CompetitionScoreSource {
    /// Expansion2_Emergencies.xml:131,166: one point per Gold gifted to
    /// the Aid Request's target. Only completed lump-sum gifts are modeled;
    /// recurring deal payments have no verified scoring cadence here.
    GoldGift,
    /// `FromProject`: a project completed in a city, worth the
    /// `competition_score` it declares.
    Project,
    /// The eight `WORLDS_FAIR_SCORE_GPP_*` rows, `ScoreAmount="1"` for every
    /// class: one point per Great Person Point generated, each turn.
    GreatPersonPointsPerTurn,
    /// `NOBEL_PRIZE_PEACE_SCORE_FROM_FAVOR`, `FromFavor="true"`
    /// `ScoreAmount="1"`: one point per Diplomatic Favor generated, each turn.
    DiplomaticFavorPerTurn,
    /// `FromDistrict`: `amount` each turn for every city holding the district.
    DistrictPerTurn { district: &'static str, amount: f64 },
    /// `FromBuilding`: `amount` each turn for every city holding the building.
    BuildingPerTurn { building: &'static str, amount: f64 },
    /// `CLIMATE_ACCORDS_SCORE_CO2` (`FromCO2Footprint="true"`,
    /// `ScoreAmount="1"`, "Having CO2 emissions much lower than the biggest
    /// CO2 polluter"): each turn, one point for every unit of CO2 the member
    /// that emitted the most this turn emitted over this one, so the biggest
    /// polluter scores nothing.
    ///
    /// The data never says how much lower, so it was read off the live
    /// host's own scores (2026-12-15). In the one live Climate Accords whose
    /// six members were the whole world (`civvis-t11-20261206T035623Z`,
    /// t172-174), the members' per-turn increments summed to exactly six times
    /// the top emitter's rate less the world's: 188 and 185 predicted, 188 and
    /// 185 scored. The top emitter's increment was 0 in 83% of 255 live
    /// turn-pairs across 18 Deity games. Our seat, emitting 0-8 a turn against
    /// a polluter's ~50, took the gold in all eight Climate Accords those games
    /// finished, which the project rows alone never paid anyone natively.
    Co2BelowThePolluter,
    /// `FromAtWar`, "Being at War with the Target will reduce your score":
    /// `cost` each turn the member is at war with the target. Live members at
    /// war lost exactly the shipped 30 (Send Aid) or 200 (Send Military Aid) a
    /// turn, from the turn the war began; see `docs/FIDELITY.md`.
    WarWithTargetPerTurn { cost: f64 },
}

/// The event that seats a native scored competition.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NativeCompetitionTrigger {
    /// The regular World Congress selects a scored competition.
    Congress,
    /// A player lost population to a random disaster.
    RandomDisasterPopulationLoss,
    /// A civilization the target already has 200 grievances against declares war.
    WarWithGrievances,
}

/// The portion of a scored competition CIVVIS can faithfully seat itself.
///
/// The World Congress trigger is shared, but each emergency's requirements
/// constrain its era. Keeping that source data beside its DVP award prevents a
/// project prerequisite from accidentally deciding when the congress may offer
/// the competition.
#[derive(Clone, Copy, PartialEq, Debug)]
struct NativeCompetitionSpec {
    kind: &'static str,
    diplomatic_victory_points: i64,
    /// EmergencyRewards.TopTier pays Gold and Silver. BottomTier pays Bronze.
    top_tier_favor: f64,
    bottom_tier_favor: f64,
    scoring: &'static [CompetitionScoreSource],
    trigger: NativeCompetitionTrigger,
    duration: u32,
    lockout: u32,
    minimum_world_era: usize,
    maximum_world_era: Option<usize>,
    /// A civilization ability the game must contain before this competition
    /// exists at all — the emergency's
    /// `REQUIREMENT_GAME_HAS_CIVILIZATION_OR_LEADER_TRAIT`.
    required_civilization_ability: Option<&'static str>,
}

impl NativeCompetitionSpec {
    fn offered_in_world_era(self, era: usize) -> bool {
        era >= self.minimum_world_era && self.maximum_world_era.is_none_or(|maximum| era <= maximum)
    }

    fn counts(self, source: CompetitionScoreSource) -> bool {
        self.scoring.contains(&source)
    }
}

/// A scored competition CIVVIS runs itself, rather than observing on a host.
///
/// ★★★★★ THE HALF OF THE DIPLOMATIC LANE A NATIVE GAME NEVER HAD. Gathering
/// Storm pays a Diplomatic Victory Point to the first-place finisher of a
/// scored competition, and they recur for the whole second half of a game.
/// Live, 19.6% of terminal games end in a rival's diplomatic victory; on the
/// contested native screen CIVVIS produced 1.7%.
///
/// ⚠ **"Without them a native empire has no route to twenty" is what this
/// comment said, and #2379's census says otherwise.** At the standard screen's
/// shape — 6 majors, 74×46 continents, nine city-states, Online, 250 turns,
/// 150 paired seeds an arm from 41000 — the leading empire finishes on a
/// **median of 13** of the 20 with competitions off, and 3 of 150 games crossed
/// the line without one; the congress resolution at ±2 from the Modern era does
/// most of that. Turning all seven competitions on is worth **+0.35 points to
/// the leader per game (95% CI +0.05 to +0.64)** and moved the diplomatic
/// ending share from 3/150 to 0/150. The lane is short by about a third, not
/// unreachable, and this closes a fraction of the gap rather than the whole of
/// it — which is why the flag ships off. See `docs/FIDELITY.md`.
///
/// Unlike [`HostCompetition`], which is one mirrored seat's view of a host's
/// competition, this holds every seat's score because CIVVIS is running it.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Competition {
    /// Firaxis emergency type, so a seat cannot tell this from a host one.
    pub kind: String,
    /// First turn on which the competition is no longer current.
    pub ends: u32,
    /// The player a targeted aid request is helping, if it has one.
    ///
    /// A target is not an emergency member and therefore cannot access the
    /// request's scoring project. Older saves held only no-target congress
    /// competitions, so they deserialize as no target.
    #[serde(default)]
    pub target: Option<usize>,
    /// Score by player id. A seat that has scored nothing is absent.
    pub scores: BTreeMap<usize, f64>,
    /// Who takes part: those who voted for an Aid Request. Empty for the
    /// Congress's own competitions, which every major is in.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub members: BTreeSet<usize>,
}

impl Competition {
    /// Whether `pid` may score in it.
    pub fn admits(&self, pid: usize) -> bool {
        self.target != Some(pid) && (self.members.is_empty() || self.members.contains(&pid))
    }
}

/// Every blow that has landed on a city this game.
///
/// A war ledger says who declared and who lost units; it cannot say whether an
/// army ever reached a city at all. Measured over 12 full-length six-player
/// games the AI chooses Conquest about 26% of its turns and its forces engage
/// about 22% of theirs, yet roughly 0.3 cities fall per game and no capital has
/// ever fallen — so the question is which link between engaging and capturing
/// is missing, and only the city-damage funnel can answer it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiegeCensus {
    /// Times a city took damage from anyone.
    pub blows: u64,
    /// Total health struck off cities, walls excluded.
    pub damage: i64,
    /// Times a wall was knocked from standing to flat.
    pub walls_breached: u64,
    /// Times damage took a city's garrison to zero *inside*
    /// [`Game::city_take_damage`]. This is not the same as the city being left
    /// depleted: only a Bombard-class shot may leave a garrison at zero, and an
    /// ordinary ranged attack has its caller restore it to 1 immediately
    /// afterwards, so this overcounts by every reverted crossing. Use
    /// [`SiegeCensus::left_depleted`] for cities that were actually left open.
    pub cities_reduced: u64,
    /// Times a city was actually left standing at zero garrison, which is the
    /// state a melee unit can walk into. A barbarian never captures and leaves
    /// the city at 1 instead.
    pub left_depleted: u64,
    /// Of those, how many had a melee-capable unit of the depleting side already
    /// adjacent **with movement remaining** — that is, a capture that was
    /// available that same turn and simply was not taken.
    ///
    /// This is the count that separates the two remaining explanations. Doubling
    /// the number of cities left depleted cut captures by 61%, so opening cities
    /// is not what is missing; either the AI declines captures it could make, or
    /// the piece that could make them is always already spent.
    pub depleted_with_a_taker_ready: u64,
    /// Of those reductions, how many happened with a melee-capable unit of the
    /// attacking side already standing next to the city, so occupying it was
    /// available that turn.
    ///
    /// This is the discriminating count. Only melee can walk into a city, and
    /// an unoccupied city at zero health heals, so 663 reductions against 23
    /// captures has exactly two explanations: the AI declines a capture it
    /// could make, or it never has anyone there to make it. Attack valuation
    /// already pays 520+ for a capture and only vetoes one that loyalty would
    /// flip back within four turns, which points at the second — but pointing
    /// is not measuring.
    pub reduced_with_melee_adjacent: u64,
}

/// What the game's disasters did, by class and by the civilization hit.
/// Losses count everything nobody caused: the random disasters, the sea
/// rising over a coast, and a reactor accident.
///
/// A disaster tells the civilization it lands on and nobody else
/// (`Game::note_disaster`), and a finished world keeps only the scars that
/// were never repaired, so neither says how hard a game was hit. Chaos
/// Monkey (`src/chaos_monkey.rs`) plays the same world at several disaster
/// frequencies and needs exactly that: how many of each class struck, and
/// what each civilization lost to them. Counted where the damage is done
/// and, like [`SiegeCensus`], read by evaluators only: no rule reads it and
/// a save does not carry it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisasterCensus {
    /// Disasters that struck, by class (`volcanic_eruption`, `river_flood`,
    /// `drought`, the four storms, the two fires). A roll that found nowhere
    /// to land is not counted.
    pub events: BTreeMap<String, u32>,
    /// What each civilization lost, by player index.
    pub losses: BTreeMap<usize, DisasterLosses>,
}

/// The protections a city has against disasters
/// (`Game::city_disaster_shelter`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisasterShelter {
    /// Liang's Reinforced Materials: nothing a disaster does touches it.
    pub immune: bool,
    /// A Dam or the Great Bath holds its river.
    pub flood: bool,
    /// An Aqueduct, a Bath or a Dam keeps its Food through a drought.
    pub drought: bool,
    /// A Flood Barrier keeps the sea off its lowlands.
    pub coast: bool,
}

/// One civilization's losses to disasters over a game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisasterLosses {
    /// Citizens killed in its cities.
    pub citizens: u32,
    /// Times one of its improvements or districts was left pillaged.
    pub tiles: u32,
    /// Units destroyed.
    pub units: u32,
}

/// What one belligerent has had taken from it in a war — never what it
/// inflicted, so the two sides of a war read as two columns of the same
/// ledger rather than two versions of it.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug, Default)]
pub struct WarLosses {
    pub units: u32,
    pub cities: u32,
    /// Unit names include their formation (for example, `knight corps`) so
    /// the infobox can name the force that was actually destroyed instead of
    /// reducing every casualty to an anonymous counter.
    #[serde(default)]
    pub unit_kinds: BTreeMap<String, u32>,
    /// A city can change hands more than once. Keep every loss in order rather
    /// than a set so the ledger still accounts for each capture.
    #[serde(default)]
    pub city_names: Vec<String>,
    /// The same losses with the facts that rank them. Older saves carry only
    /// `city_names`, so this is additive rather than a replacement.
    #[serde(default)]
    pub city_losses: Vec<WarCityLoss>,
}

/// One city taken in a war, recorded as it falls.
///
/// A war log that lists lost cities has to rank them, and neither fact needed
/// for that survives the event: a razed city has no population left to read,
/// and a captured one keeps growing under its new owner. A capital is the
/// largest loss a civilization can take; after that, the population that
/// changed hands is the readable stand-in for how much city was lost.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct WarCityLoss {
    pub name: String,
    pub turn: u32,
    /// Population at the moment it was taken.
    pub pop: i32,
    /// Whether it was the loser's own capital, not merely a capital it held.
    pub capital: bool,
}

/// One civilization's interval in a war. City-states are real belligerents
/// even though their diplomatic relation is derived from their Suzerain, so
/// participation is captured while the war is live rather than reconstructed
/// from whatever the envoy table happens to say later.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct WarParticipation {
    pub player: usize,
    /// `true` is the declaring coalition (the left column in the infobox).
    pub declarer_side: bool,
    /// A city-state's Suzerain when it entered; `None` for a principal civ.
    pub suzerain: Option<usize>,
    pub entered: u32,
    pub exited: Option<u32>,
    /// Public military score at entry, which is the start-of-war strength for
    /// original belligerents and the entry strength for a late participant.
    pub strength: i64,
    /// Highest unit-only military score observed while this interval was active.
    /// `None` identifies a save written before war-strength history existed.
    #[serde(default)]
    pub peak_strength: Option<i64>,
    /// Each unit that attacked, defended, intercepted, or pillaged during this
    /// participation interval, valued with the same health-adjusted base
    /// strength used by `military_power`. Keeping the per-unit high-water mark
    /// makes the total durable after casualties and prevents repeat attacks
    /// from inflating a belligerent's effort.
    #[serde(default)]
    pub saw_action_units: BTreeMap<u32, i64>,
}

/// Terms attached to one bilateral exit from a potentially larger conflict.
/// Multiple entries let an ally peace out before the principal war ends.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct WarPeace {
    pub turn: u32,
    pub first: usize,
    pub second: usize,
    pub terms: Vec<String>,
}

/// A turning point in a war: its declaration, a city changing hands, the
/// peace. Unit casualties are itemized separately from this chronology so a
/// hundred skirmishes cannot bury the moments that decided the conflict.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct WarHighlight {
    pub turn: u32,
    /// `declared`, `city_captured`, `capital_captured`, `city_razed`,
    /// `nuclear_strike`, `peace`, `coalition` or `conquest`.
    pub kind: String,
    /// The player who acted, and the one it happened to.
    pub actor: usize,
    pub subject: usize,
    pub city: Option<String>,
}

/// A place where a war was fought.  Unlike the units and borders on the live
/// map, these sites survive peace, conquest, later rebuilding and a reload, so
/// a client can return to the battlefield and show what became of it.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct WarTheaterSite {
    pub turn: u32,
    pub pos: Pos,
}

/// One way a device can reach its target this turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WmdPlatform {
    /// `missile_silo`, or the kind of the unit carrying the device.
    pub kind: Name,
    /// Where the device leaves from.
    pub from: Pos,
    /// The carrier, which spends its attack on the launch. A silo has none.
    pub unit: Option<u32>,
    pub distance: i32,
}

/// Bounded ring of recent unit movement trails (`O(1)` front eviction on
/// `pop_front` instead of shifting the full `TRAILS_KEPT` buffer on every step).
#[derive(Clone, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UnitMoveTrails(std::collections::VecDeque<UnitMoveTrail>);

impl UnitMoveTrails {
    #[inline]
    pub fn push(&mut self, trail: UnitMoveTrail) {
        self.0.push_back(trail);
    }

    #[inline]
    pub fn first(&self) -> Option<&UnitMoveTrail> {
        self.0.front()
    }

    #[inline]
    pub fn last(&self) -> Option<&UnitMoveTrail> {
        self.0.back()
    }

    #[inline]
    pub fn last_mut(&mut self) -> Option<&mut UnitMoveTrail> {
        self.0.back_mut()
    }

    #[inline]
    pub fn pop_front(&mut self) -> Option<UnitMoveTrail> {
        self.0.pop_front()
    }

    #[inline]
    pub fn from_vec(v: Vec<UnitMoveTrail>) -> Self {
        Self(v.into())
    }

    #[inline]
    pub fn into_vec(self) -> Vec<UnitMoveTrail> {
        self.0.into()
    }
}

impl std::ops::Deref for UnitMoveTrails {
    type Target = std::collections::VecDeque<UnitMoveTrail>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for UnitMoveTrails {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// The game's record of itself: what the rules write and never read back.
///
/// `docs/CORE_STATE.md` measured it: blank any of these in a save and the
/// rest of the world replays identically, and fresh agents play the same
/// game. A search branch, a debugger fork or a planning copy therefore pays a
/// pointer per record, and copies one only if it writes to it.
#[derive(Clone, Default)]
pub struct Chronicle {
    /// The wars that ended, oldest first and bounded — long enough for a
    /// client to show what a peace cost, short enough not to grow forever.
    pub concluded_wars: Arc<Vec<WarRecord>>,
    /// Every nuclear detonation, oldest first and bounded. The tail is what a
    /// client animates and what a log describes.
    pub nuclear_strikes: Arc<Vec<NuclearStrike>>,
    /// Every major civilization's yields and city count, one row per
    /// civilization per turn, oldest first: the result screen's graphs. Only
    /// the played world writes to it.
    pub turn_stats: Arc<Vec<TurnStats>>,
    /// Where each unit has walked lately, oldest first and bounded like the
    /// strike ledger: a client draws the recent tail.
    pub unit_move_trails: Arc<UnitMoveTrails>,
    /// Per-civilization event stream; see [`Event`]. Shared until written.
    pub events: EventLog,
    /// What has actually landed on cities this game, for evaluators.
    pub siege: SiegeCensus,
    /// What disasters did this game, for evaluators.
    pub disasters: DisasterCensus,
}

impl Chronicle {
    pub fn concluded_wars_mut(&mut self) -> &mut Vec<WarRecord> {
        Arc::make_mut(&mut self.concluded_wars)
    }

    pub fn nuclear_strikes_mut(&mut self) -> &mut Vec<NuclearStrike> {
        Arc::make_mut(&mut self.nuclear_strikes)
    }

    pub fn turn_stats_mut(&mut self) -> &mut Vec<TurnStats> {
        Arc::make_mut(&mut self.turn_stats)
    }

    pub fn unit_move_trails_mut(&mut self) -> &mut UnitMoveTrails {
        Arc::make_mut(&mut self.unit_move_trails)
    }
}

/// One detonation, recorded on the game rather than reconstructed from its
/// consequences.
///
/// A nuclear strike is the loudest single event a game contains, and three
/// separate surfaces need the *same* account of it: the notification log has
/// to name it, the war ledger has to place it in the war it was used in, and a
/// client has to put a fireball on the tile it landed on. Diffing the board
/// answers none of those — a halved city and a ring of fallout do not say who
/// fired, from what, or with which device — so the engine writes the account
/// once and everybody reads it.
/// One major civilization's empire for one turn, as `begin_turn` paid it:
/// the Science, Culture, Production, Faith and net Gold it collected and the
/// cities it held. The result screen draws the whole game from these rows,
/// the way Civ VI's end-of-game graphs do.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub struct TurnStats {
    pub turn: u32,
    pub player: u16,
    pub cities: u16,
    pub science: f32,
    pub culture: f32,
    pub production: f32,
    pub faith: f32,
    pub gold: f32,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct NuclearStrike {
    /// Unique for the life of the game, so a client can tell a fresh
    /// detonation from one it has already animated without comparing fields.
    pub id: u32,
    pub turn: u32,
    pub attacker: usize,
    /// Ground zero.
    pub target: Pos,
    pub thermonuclear: bool,
    /// What carried the shot — `city`, `missile_silo` or `nuclear_submarine` —
    /// and the tile it was fired from.
    pub platform: String,
    pub launched_from: Pos,
    pub blast_radius: i32,
    pub fallout_until: u32,
    /// Everyone whose city, unit or territory the blast touched.
    pub victims: BTreeSet<usize>,
    /// Cities inside the radius, named as they stood before the blast halved
    /// them.
    pub cities: Vec<String>,
    pub units_destroyed: u32,
}

/// The tile-by-tile route one unit walked, recorded as it stepped rather than
/// reconstructed from a board diff.
///
/// A spectator frame is one seat's whole turn, so the board alone says only
/// where a unit ended up — not which tiles carried it there. The client draws
/// these as movement tails and walks its move animation along them, so the
/// route has to be the executed truth: a ZOC stop or an exhausted unit ends
/// the record where the unit actually stood.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct UnitMoveTrail {
    pub unit: u32,
    pub owner: usize,
    pub turn: u32,
    /// The tile the unit stood on, then every tile it stepped to, in order.
    /// Always at least two entries, and every hop is adjacent: teleport-style
    /// relocations (airlift) never chain into a walked route.
    pub path: Vec<Pos>,
}

/// The engine's account of one bilateral front, so every client and every
/// reloaded save tells the same story about it. All fronts opened by one
/// declaration share `conflict`; city-states are participants in their
/// Suzerain's front rather than synthetic declarations of their own.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct WarRecord {
    /// Every front opened by the same declaration shares this id. This is the
    /// durable join key that turns a defensive-pact or team war into one
    /// conflict summary instead of one card per pair.
    #[serde(default)]
    pub conflict: u32,
    /// The declaration's named principals stay fixed even when allies join or
    /// leave, and determine the left/right orientation of every front.
    #[serde(default)]
    pub declarer: usize,
    #[serde(default)]
    pub target: usize,
    /// The declaration framework that governs warmonger/grievance outcomes
    /// for this entire conflict. Missing on old saves keeps the legacy Formal
    /// War capture baseline, preserving the accounting those saves used.
    #[serde(default)]
    pub casus_belli: Option<String>,
    /// A Joint War is a 30-turn deal, not merely a differently-labelled
    /// declaration.  This is the earliest turn this particular front may be
    /// settled; ordinary wars leave it absent and use the standard ten-turn
    /// minimum instead.
    #[serde(default)]
    pub joint_war_until: Option<u32>,
    pub aggressor: usize,
    pub defender: usize,
    pub started: u32,
    pub ended: Option<u32>,
    pub losses: BTreeMap<usize, WarLosses>,
    #[serde(default)]
    pub participants: Vec<WarParticipation>,
    #[serde(default)]
    pub peace_terms: Vec<WarPeace>,
    /// What peace gives back for captured cities their captor has not kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capture_refunds: Vec<CaptureRefund>,
    pub highlights: Vec<WarHighlight>,
    /// Recent places where this front saw action, oldest first.  The bounded
    /// tail describes the current theater while a war is active and becomes a
    /// durable aftermath target once it is over.
    #[serde(default)]
    pub theater: Vec<WarTheaterSite>,
}

/// `WARMONGER_STOP_OCCUPYING_REFUND_PERCENT`: Grievances `former` holds
/// against `captor` for a city `captor` took and then lost.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct CaptureRefund {
    pub former: usize,
    pub captor: usize,
    pub amount: f64,
}

// `WarRecord` is `Eq`, and a charge is never NaN.
impl Eq for CaptureRefund {}

/// Metadata shared by every front opened from one declaration.
struct WarDeclaration {
    conflict: u32,
    declarer: usize,
    target: usize,
    declared_front: bool,
    casus_belli: Option<String>,
    joint_war_until: Option<u32>,
}

impl WarRecord {
    fn new(aggressor: usize, defender: usize, turn: u32, declaration: WarDeclaration) -> Self {
        let WarDeclaration {
            conflict,
            declarer,
            target,
            declared_front,
            casus_belli,
            joint_war_until,
        } = declaration;
        Self {
            conflict,
            declarer,
            target,
            casus_belli,
            joint_war_until,
            aggressor,
            defender,
            started: turn,
            ended: None,
            losses: BTreeMap::new(),
            participants: Vec::new(),
            peace_terms: Vec::new(),
            capture_refunds: Vec::new(),
            highlights: declared_front
                .then(|| WarHighlight {
                    turn,
                    kind: "declared".into(),
                    actor: declarer,
                    subject: target,
                    city: None,
                })
                .into_iter()
                .collect(),
            theater: Vec::new(),
        }
    }

    fn record_theater_site(&mut self, turn: u32, pos: Pos) {
        if self
            .theater
            .iter()
            .rev()
            .take_while(|site| site.turn == turn)
            .any(|site| site.pos == pos)
        {
            return;
        }
        self.theater.push(WarTheaterSite { turn, pos });
        const THEATER_SITES_KEPT: usize = 64;
        if self.theater.len() > THEATER_SITES_KEPT {
            self.theater
                .drain(..self.theater.len() - THEATER_SITES_KEPT);
        }
    }

    pub fn losses_for(&self, player: usize) -> WarLosses {
        self.losses.get(&player).cloned().unwrap_or_default()
    }
}

/// A pre-negotiated, one-click offer for the human/AI Quick Deals surface.
/// Values are expressed in equivalent lump Gold and are positive for both
/// parties by construction.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct QuickDeal {
    pub partner: usize,
    pub category: String,
    pub item: String,
    pub direction: String,
    pub offer: DealItems,
    pub request: DealItems,
    pub my_value: f64,
    pub partner_value: f64,
}

/// A physical Firaxis Great Person that the live bridge cannot currently use.
///
/// Headless CIVVIS games retire Great People immediately and therefore leave
/// this empty. The live mirror fills it only for a person whose host-validated
/// activation-plot list is empty, so an AI can create the missing district,
/// Great Work capacity, Wonder, or eligible unit instead of treating the
/// person standing in the capital as already spent.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LiveGreatPersonActivationNeed {
    /// CIVVIS class spelling, such as `scientist` or `writer`.
    pub kind: String,
    /// Firaxis individual spelling with its prefix removed and lowercased.
    /// This is optional because older control-mod exports did not include it.
    #[serde(default)]
    pub individual: Option<String>,
    /// CIVVIS district-family spelling for an individual's authoritative hard
    /// prerequisite. `None` means Firaxis named no completed-district gate.
    #[serde(default)]
    pub required_district: Option<String>,
    /// CIVVIS building-family spelling for Firaxis's
    /// `ActionRequiresMissingBuildingType` gate. This is a negative
    /// prerequisite: the building must be absent because the activation may
    /// supply it (James of St. George is the stock example).
    #[serde(default)]
    pub required_missing_building: Option<String>,
    /// CIVVIS Great Work object kind for Firaxis's
    /// `ActionRequiresCityGreatWorkObjectType` gate, such as `artifact`.
    #[serde(default)]
    pub required_great_work: Option<String>,
}

/// Aggregate public standings reported by an authoritative host for one
/// civilization.
///
/// A live mirror deliberately keeps fogged cities and units out of the board,
/// but Civilization VI's standings expose these empire-wide totals. Keeping
/// them separate from the reconstructed objects lets the HUD be exact without
/// manufacturing hidden locations, infrastructure, or armies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ObservedPublicEmpireStats {
    pub city_count: Option<usize>,
    pub population: Option<i32>,
    pub wonder_count: Option<usize>,
    pub suzerain_count: Option<usize>,
    pub nuclear_devices: Option<i64>,
    pub thermonuclear_devices: Option<i64>,
    pub techs: Option<usize>,
    /// Highest research era, independent of the private technology identities.
    /// Colonial War must not read a redacted tree as an Ancient-era rival.
    #[serde(default)]
    pub tech_era: Option<usize>,
    pub civics: Option<usize>,
    pub tourism_per_turn: Option<f64>,
    /// The culture victory's two public counters as the host's World Rankings
    /// screen shows them for every major: tourists visiting this civilization,
    /// and its own staycationers (the bar every rival must clear).
    /// `#[serde(default)]` keeps saves from before these fields loadable.
    #[serde(default)]
    pub foreign_tourists: Option<usize>,
    #[serde(default)]
    pub domestic_tourists: Option<usize>,
    /// Match the public victory ratio even before contacting each major.
    #[serde(default)]
    pub culture_tourists_required: Option<i64>,
    /// The engine's own turns until this major wins on Culture
    /// (`GetTurnsUntilVictory`); a negative reading means it reports none.
    #[serde(default)]
    pub culture_turns_to_victory: Option<f64>,
    /// Two more of that screen's own lane numbers: the religion lane's cities
    /// following this seat's religion (`GetNumCitiesFollowingReligion`, which
    /// counts cities the seat has never seen) and the domination lane's
    /// military strength without the treasury
    /// (`GetMilitaryStrengthWithoutTreasury` — the army alone, where
    /// `observed_military_power` is the ribbon figure with Gold folded in).
    #[serde(default)]
    pub cities_following_religion: Option<usize>,
    /// Native World Rankings' converted major civilizations and living major
    /// civilizations for this founder. Unlike city totals this is the victory
    /// tally, including the aggregate contribution of unmet civilizations.
    #[serde(default)]
    pub religious_conversion: Option<[usize; 2]>,
    #[serde(default)]
    pub military_no_treasury: Option<f64>,
    /// Civilization VI's authoritative Science Victory Points from World
    /// Rankings. This is intentionally separate from `Player`'s native-game
    /// travel simulation: a live host can use a nonstandard victory target.
    #[serde(default)]
    pub science_victory_points: Option<f64>,
    /// Current science-victory movement per turn as Firaxis counts it. In
    /// particular this reflects which repeatable laser stations are active,
    /// including whether a Terrestrial Laser Station is powered.
    #[serde(default)]
    pub science_victory_points_per_turn: Option<f64>,
    /// The host's total Science Victory Points required for its game speed.
    #[serde(default)]
    pub science_victory_points_needed: Option<f64>,
    /// Every unit the host says this seat fields, and how many of them are
    /// military, counted off its whole roster. The board itself holds only
    /// the rival units the seat can see, so the standings' UNIT column reads
    /// these rather than counting the board. `None` on an export from before
    /// the host sent them.
    #[serde(default)]
    pub unit_count: Option<usize>,
    #[serde(default)]
    pub military_unit_count: Option<usize>,
}

/// Everything about one seat that the rules never read back
/// (`docs/CORE_STATE.md`): what the seat has seen (its last-seen tiles and
/// cities, and what it saw this turn), what it has done (combat and unit
/// lifetime tallies), and what a live Civilization VI host reported about it
/// (`live_*`, `observed_*`, `borders_enforced`, empty in self-play). See
/// `Player::aside`.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct PlayerAside {
    /// Tiles this civilization has seen at any point during its active player
    /// turn. Current sight remains authoritative for rules and targeting; this
    /// short-lived union exists so the map can keep the just-seen frame lit
    /// until this player's End Turn, then fall back to ordinary fog memory.
    #[serde(default)]
    pub turn_visible: BTreeSet<Pos>,
    /// `turn_visible` as map-grid bits, so a refresh adds only the hexes the
    /// union lacks; see `Game::record_turn_visibility`. Never saved: a set
    /// whose size has moved since they were taken has them rebuilt first.
    #[serde(skip)]
    pub turn_visible_bits: TurnSightBits,
    /// Rival units last observed during this active player turn. Unlike the
    /// long-term map memory, these contacts survive only until End Turn.
    #[serde(default, deserialize_with = "numbered_keys")]
    pub turn_units: BTreeMap<u32, Unit>,
    /// Per-tile last-known state. Unlike `explored`, this does not update
    /// while a tile is under fog, so improvements, ownership, disasters, and
    /// other changes cannot leak through a player observation.
    #[serde(default)]
    pub remembered_tiles: TileMemory,
    /// Last public City Center state observed by this player.
    #[serde(default, deserialize_with = "numbered_keys")]
    pub remembered_cities: BTreeMap<u32, RememberedCity>,
    /// The exact Great Person classes Firaxis is offering right now, when a
    /// live mirror supplied that screen. `None` preserves CIVVIS's native
    /// global roster for headless games, older exports, and saved games;
    /// `Some(empty)` is the host's authoritative answer that no class can be
    /// recruited this turn.
    #[serde(default)]
    pub live_great_person_offers: Option<BTreeSet<String>>,
    /// Open native Great Work slot kinds after retaining each work in its
    /// observed building. None means occupancy was not exported; this is a
    /// spending input, not a restriction on recruiting a physical Great Person.
    #[serde(default)]
    pub live_open_great_work_slots: Option<BTreeSet<String>>,
    /// The exact named individual Firaxis is offering for each class. A
    /// mirrored controller uses this to distinguish a Space Race Engineer
    /// from an otherwise-valid Engineer whose effect belongs to another
    /// victory plan. Empty on native boards and older exports.
    #[serde(default)]
    pub live_great_person_offer_individuals: BTreeMap<String, String>,
    /// Hard activation prerequisites of the *live* named offer, keyed by
    /// Great Person class. Headless games leave this empty; the Firaxis mirror
    /// fills it only when an offered individual names a completed district the
    /// empire does not have.
    #[serde(default)]
    pub live_great_person_offer_blockers: BTreeMap<String, String>,
    /// Physical Great People in a mirrored Civilization VI game for whom the
    /// host currently exposes no legal activation plot. This is mirror input,
    /// never persistent policy; an empty/default value preserves ordinary
    /// engine and old-save behavior.
    #[serde(default)]
    pub live_great_person_activation_needs: Vec<LiveGreatPersonActivationNeed>,
    /// The Great Person classes the mirrored Civilization VI game has nobody
    /// left to recruit in, when the host says. `None` in headless games and
    /// on older exports: the engine then falls back to its own roster
    /// (`current_great_person`). `Some(set)` is the host's answer — a class in
    /// it has no unclaimed individual anywhere on the timeline, and its
    /// points are the ones Firaxis turns into Faith
    /// (`great_person_class_earnable`, `unused_great_person_faith`).
    #[serde(default)]
    pub live_great_person_exhausted: Option<BTreeSet<String>>,
    /// How many majors the host says are alive, the seat included: the
    /// World Congress standing (`congress_dvp`, one entry per alive major,
    /// met or not). `None` headless and before the first standing. The
    /// mirror plants a seat for every major at setup and never retires one,
    /// so an eliminated major stays `alive` on the board; see
    /// `AdvancedAi::retire_defeated_majors`.
    #[serde(default)]
    pub live_living_majors: Option<usize>,
    /// Whether this seat's border is ENFORCED at all, when a live host has
    /// said so. Civilization VI shuts a civilization's territory to foreign
    /// units only once that civilization holds Early Empire
    /// (`CIVIC_ENFORCE_BORDERS` hangs off `CIVIC_EARLY_EMPIRE`), and a
    /// native game reads that off the seat's own civics through
    /// [`Game::enforces_borders`]. A mirrored board does not model a rival's
    /// or a city-state's civics, so without this it answered "no border" for
    /// every foreign seat and walked military units into ground the host
    /// refuses: run civvis-20260826T184456Z sent 122 military steps into a
    /// non-suzerain city-state's land and 4 % arrived, 37 into a rival's
    /// closed border and 0 arrived. `None` = derive from civics, which is
    /// every native game.
    #[serde(default)]
    pub borders_enforced: Option<bool>,
    /// Diplomatic Visibility this seat holds on each rival AS THE HOST REPORTS
    /// IT (`GetVisibilityOn`, the `GameInfo.Visibilities` index), when a live
    /// mirror has said so. A native game derives the level in
    /// [`Game::diplomatic_visibility`] from trees, missions, routes, alliances
    /// and listening posts; a mirrored board cannot see most of those sources,
    /// so without this every rival read as level 0 both ways and the combat
    /// modifier that visibility buys was never priced. Assigned from every
    /// export; empty on every native board.
    #[serde(default, deserialize_with = "numbered_keys")]
    pub observed_visibility: BTreeMap<usize, f64>,
    /// This leader's standing toward each seat AS THE HOST REPORTS IT
    /// (`GetDiplomaticStateIndex`, `DiplomacyActionView.lua:870`), without the
    /// `DIPLO_STATE_` prefix: `FRIENDLY`, `NEUTRAL`, `UNFRIENDLY`,
    /// `DENOUNCED`, `DECLARED_FRIEND`, `ALLIED`, `WAR`. The treaty states are
    /// already applied as treaties; the attitudes are what a live seat needs
    /// before it asks for one, since the host's leaders value a declared
    /// friendship only from `FRIENDLY`. Assigned from every export; empty on
    /// every native board.
    #[serde(default, deserialize_with = "numbered_keys")]
    pub observed_diplomatic_state: BTreeMap<usize, String>,
    /// Completed military-unit lives by the kind the unit carried when it
    /// left play. Live units are composed with this by
    /// [`Game::unit_lifetime_stats`].
    #[serde(default)]
    pub unit_lifetimes: BTreeMap<Name, UnitLifetimeStats>,
    /// Units killed and lost in combat, civilians taken and lost. Observes
    /// only; absent from a save while empty. See `game/combat_ledger.rs`.
    #[serde(default, skip_serializing_if = "CombatLedger::is_empty")]
    pub combat_ledger: CombatLedger,
}

/// A map keyed by numbers, read back from a flattened save.
///
/// `PlayerAside` is `#[serde(flatten)]` into `Player`, and serde reads a
/// flattened struct from a buffered copy of the document, where a JSON object
/// key is only ever a string: the `"5"` that `serde_json` would have turned
/// into a `u32` stays `"5"` and fails. This reads the keys as text and parses
/// them, which is what a direct read did.
fn numbered_keys<'de, D, K, V>(deserializer: D) -> Result<BTreeMap<K, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    K: std::str::FromStr + Ord,
    V: Deserialize<'de>,
{
    BTreeMap::<String, V>::deserialize(deserializer)?
        .into_iter()
        .map(|(key, value)| {
            key.parse::<K>()
                .map(|key| (key, value))
                .map_err(|_| serde::de::Error::custom(format!("map key {key:?} is not a number")))
        })
        .collect()
}

/// [`PlayerAside::turn_visible`] as grid bits, with the size the set had when
/// they last matched it. A size that has moved since (End Turn's clear, a
/// load, an edit made anywhere but `Game::record_turn_visibility`) means the
/// bits are rebuilt from the set before they are trusted.
#[derive(Clone, Default)]
pub struct TurnSightBits {
    bits: TileBits,
    len: usize,
}

/// `PlayerAside` behind an `Arc`, saved as its fields so a save reads exactly
/// as it did when they sat in `Player`.
#[derive(Clone, Default)]
pub struct SharedAside(pub(crate) Arc<PlayerAside>, u64);

impl SharedAside {
    #[inline]
    pub(in crate::game) fn epoch(&self) -> u64 {
        self.1
    }

    #[inline]
    pub(in crate::game) fn as_ptr(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }
}

impl Serialize for SharedAside {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.as_ref().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SharedAside {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        PlayerAside::deserialize(deserializer)
            .map(|memory| SharedAside(Arc::new(memory), fresh_players_stamp()))
    }
}

impl std::ops::Deref for Player {
    type Target = PlayerAside;

    fn deref(&self) -> &PlayerAside {
        &self.aside.0
    }
}

impl std::ops::DerefMut for Player {
    fn deref_mut(&mut self) -> &mut PlayerAside {
        self.aside.1 = fresh_players_stamp();
        Arc::make_mut(&mut self.aside.0)
    }
}

/// Whether `key` names one of the stock agents' own notes rather than a
/// tally the rules keep. Every one of these is written from inside an
/// agent's turn, outside any action. Asked on every counter access, so it is
/// a pair of `match`es rather than a scan.
pub fn is_agent_note(key: &str) -> bool {
    let namespaced = key.split_once(':').is_some_and(|(head, _)| {
        matches!(
            head,
            "air_surge"
                | "band_hunt"
                | "campaign"
                | "city_state_harvest"
                | "city_state_stone"
                | "coalition"
                | "commit"
                | "contested_land"
                | "diplo_allies_every_friend"
                | "edge_unit"
                | "elimination-yields-to-a-launch-2"
                | "eoe"
                | "faith_strike"
                | "heretic_hunt"
                | "one_war"
                | "pad_raid"
                | "player"
                | "raid_prize"
                | "research_alliance"
                | "siege-promotions"
                | "siege-road"
        )
    });
    namespaced
        || matches!(
            key,
            "culture_heist_posts"
                | "culture_heists"
                | "denial_denunciations"
                | "denial_pillages"
                | "denial_spies_trained"
                | "denial_spy_posts"
                | "denial_wars"
                | "denunciations_withheld"
                | "duel_scout_claims"
                | "edge_raid_wars"
                | "every_pad_disrupts"
                | "every_pad_posts"
                | "kristina_plaza_claims"
                | "land_eye_claims"
                | "leader_mass_posts"
                | "native_active_laser_disrupts"
                | "plaza_district_claims"
                | "plaza_tier_claims"
                | "racer_cover_posts"
                | "racer_spy_posts"
                | "racer_spy_searches"
                | "racer_spy_unrunnable_offers_left"
                | "raid_wars"
                | "score_wonder_finishes"
                | "score_wonder_losses"
                | "score_wonder_starts"
                | "sea_scout_claims"
                | "seen_pad_disrupts"
                | "seen_pad_posts"
                | "sources_before_disrupt"
                | "space_person_project_claims"
                | "spy_steals"
                | "steal_spies_trained"
                | "wounded_ships_sailed_on"
                | "wounded_walked_home"
        )
}

const RULE_HOT_WARLORDS_THRONE: u16 = 1 << 0;
const RULE_HOT_GP_OIL: u16 = 1 << 1;
const RULE_HOT_INQUISITION: u16 = 1 << 2;
const RULE_HOT_FUTURE_TECH: u16 = 1 << 3;
const RULE_HOT_GP_LIBRARY: u16 = 1 << 4;
const RULE_HOT_GP_UNIVERSITY: u16 = 1 << 5;
const RULE_HOT_GP_RESEARCH_LAB: u16 = 1 << 6;
const RULE_HOT_GP_WORKSHOP: u16 = 1 << 7;
const RULE_HOT_GP_STRAT_ROUTE: u16 = 1 << 8;
const RULE_HOT_EMERG_ROUTE: u16 = 1 << 9;
const RULE_HOT_TRADING_POST: u16 = 1 << 10;
const RULE_HOT_GREAT_WORK: u16 = 1 << 11;
const RULE_HOT_GP_FACTORY: u16 = 1 << 12;
/// Leif Erikson and Rajendra Chola, whose effects ships ask about each time
/// they move, look around or fight.
const RULE_HOT_GP_SEAFARER: u16 = 1 << 13;
/// The ten turns after a war of Cyrus, Chandragupta, Robert or Curtin began.
const RULE_HOT_LEADER_WAR: u16 = 1 << 14;
const RULE_HOT_GP_BUILDING_YIELD_MASK: u16 = RULE_HOT_GP_LIBRARY
    | RULE_HOT_GP_UNIVERSITY
    | RULE_HOT_GP_RESEARCH_LAB
    | RULE_HOT_GP_WORKSHOP
    | RULE_HOT_GP_FACTORY;
const RULE_HOT_YIELD_MASK: u16 = RULE_HOT_WARLORDS_THRONE
    | RULE_HOT_GP_BUILDING_YIELD_MASK
    | RULE_HOT_GP_STRAT_ROUTE
    | RULE_HOT_EMERG_ROUTE
    | RULE_HOT_TRADING_POST
    | RULE_HOT_GREAT_WORK
    | RULE_HOT_LEADER_WAR;

#[inline]
fn rule_hot_bit(key: &str) -> u16 {
    let bytes = key.as_bytes();
    match bytes.first().copied() {
        Some(b'w') if key == "warlords_throne_until" => RULE_HOT_WARLORDS_THRONE,
        Some(b'i') if key == "inquisition" => RULE_HOT_INQUISITION,
        Some(b'l') if key.starts_with("leader_war_") => RULE_HOT_LEADER_WAR,
        Some(b'e') if key == "emergency_city_state_route_gold" => RULE_HOT_EMERG_ROUTE,
        Some(b't') => {
            if bytes.starts_with(b"trading_post_city:") {
                RULE_HOT_TRADING_POST
            } else if key == "tree_completions:future_tech" {
                RULE_HOT_FUTURE_TECH
            } else {
                0
            }
        }
        Some(b'g') => {
            if bytes.starts_with(b"great_work:") {
                RULE_HOT_GREAT_WORK
            } else if let Some(rest) = bytes.strip_prefix(b"great_person:") {
                match rest {
                    b"oil_per_turn" => RULE_HOT_GP_OIL,
                    b"library_science" => RULE_HOT_GP_LIBRARY,
                    b"university_science" => RULE_HOT_GP_UNIVERSITY,
                    b"research_lab_science" => RULE_HOT_GP_RESEARCH_LAB,
                    b"workshop_culture" => RULE_HOT_GP_WORKSHOP,
                    b"factory_production" => RULE_HOT_GP_FACTORY,
                    b"strategic_destination_trade_gold" => RULE_HOT_GP_STRAT_ROUTE,
                    b"naval_ocean_access" | b"naval_sight" | b"naval_combat_strength" => {
                        RULE_HOT_GP_SEAFARER
                    }
                    _ => 0,
                }
            } else {
                0
            }
        }
        _ => 0,
    }
}

/// A seat's named tallies, answering as one map.
///
/// The rules keep tallies here that they read back (goody huts claimed,
/// great works, project effects, historic moments). The stock agents keep
/// their own notes in the same map (commitments made and abandoned, coalition
/// offers, raids), written from inside an agent's turn rather than through any
/// action, so a replay of the game's actions could never reproduce them
/// (`docs/CORE_STATE.md`, "Leaks"). They are stored apart: `rules` is the
/// world, `notes` (shared until written) is the agents' memory. Callers use
/// one map interface and the key decides where it lives (`is_agent_note`), so
/// every reader and writer is unchanged; a save writes them as one map, as
/// before.
#[derive(Clone, Default, Debug)]
pub struct Counters {
    rules: Arc<BTreeMap<String, i64>>,
    notes: Arc<BTreeMap<String, i64>>,
    rule_hot_mask: u16,
}

impl PartialEq for Counters {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        (Arc::ptr_eq(&self.rules, &other.rules) || self.rules == other.rules)
            && (Arc::ptr_eq(&self.notes, &other.notes) || self.notes == other.notes)
    }
}

impl Counters {
    fn side(&self, key: &str) -> &BTreeMap<String, i64> {
        if is_agent_note(key) {
            &self.notes
        } else {
            &self.rules
        }
    }

    fn side_mut(&mut self, key: &str) -> &mut BTreeMap<String, i64> {
        if is_agent_note(key) {
            Arc::make_mut(&mut self.notes)
        } else {
            Arc::make_mut(&mut self.rules)
        }
    }

    #[inline]
    pub fn get(&self, key: &str) -> Option<&i64> {
        let hb = rule_hot_bit(key);
        if hb != 0 && (self.rule_hot_mask & hb) == 0 {
            return None;
        }
        self.side(key).get(key)
    }

    #[inline]
    pub fn get_mut(&mut self, key: &str) -> Option<&mut i64> {
        let hb = rule_hot_bit(key);
        if hb != 0 && (self.rule_hot_mask & hb) == 0 {
            return None;
        }
        self.side_mut(key).get_mut(key)
    }

    #[inline]
    pub fn contains_key(&self, key: &str) -> bool {
        let hb = rule_hot_bit(key);
        if hb != 0 && (self.rule_hot_mask & hb) == 0 {
            return false;
        }
        self.side(key).contains_key(key)
    }

    pub fn insert(&mut self, key: String, value: i64) -> Option<i64> {
        if !is_agent_note(&key) {
            self.rule_hot_mask |= rule_hot_bit(&key);
            Arc::make_mut(&mut self.rules).insert(key, value)
        } else {
            Arc::make_mut(&mut self.notes).insert(key, value)
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<i64> {
        self.side_mut(key).remove(key)
    }

    pub fn entry(&mut self, key: String) -> std::collections::btree_map::Entry<'_, String, i64> {
        if is_agent_note(&key) {
            Arc::make_mut(&mut self.notes).entry(key)
        } else {
            self.rule_hot_mask |= rule_hot_bit(&key);
            Arc::make_mut(&mut self.rules).entry(key)
        }
    }

    pub fn len(&self) -> usize {
        self.rules.len() + self.notes.len()
    }

    /// Take `planned`'s notes as this map's own, leaving the rules' tallies
    /// as they are. A production seat plans on a disposable view of the board
    /// (`Game::player_decision_view`) and writes its notes there; the board
    /// adopts them, so they outlive the view. Sharing, not copying: the two
    /// maps hold the same notes until one of them writes. `false` when they
    /// already did, so a plan that wrote no note costs nothing.
    pub fn adopt_notes(&mut self, planned: &Counters) -> bool {
        if Arc::ptr_eq(&self.notes, &planned.notes) {
            return false;
        }
        self.notes = Arc::clone(&planned.notes);
        true
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty() && self.notes.is_empty()
    }

    /// True if any yield-, amenity-, Great-Work-, or trade-route-affecting rule
    /// counter has ever been written to this seat (O(1) bitmask prefilter).
    #[inline]
    pub(crate) fn has_yield_rules(&self) -> bool {
        (self.rule_hot_mask & RULE_HOT_YIELD_MASK) != 0
    }

    /// True if any Great Person building-yield bonus counter (`library_science`,
    /// `university_science`, `research_lab_science`, `workshop_culture`,
    /// `factory_production`) may exist.
    #[inline]
    pub(crate) fn has_gp_building_yield_rules(&self) -> bool {
        (self.rule_hot_mask & RULE_HOT_GP_BUILDING_YIELD_MASK) != 0
    }

    /// True if a Great Person may have changed this seat's ships.
    #[inline]
    pub(crate) fn has_seafarer_rules(&self) -> bool {
        (self.rule_hot_mask & RULE_HOT_GP_SEAFARER) != 0
    }

    /// True if a leader's war ever earned this seat ten turns of its trait.
    #[inline]
    pub(crate) fn has_leader_war(&self) -> bool {
        (self.rule_hot_mask & RULE_HOT_LEADER_WAR) != 0
    }

    /// True if any `great_work:*` rule counter may exist.
    #[inline]
    pub(crate) fn has_great_work_rules(&self) -> bool {
        (self.rule_hot_mask & RULE_HOT_GREAT_WORK) != 0
    }

    /// True if any `trading_post_city:*` rule counter may exist.
    #[inline]
    pub(crate) fn has_trading_post_rules(&self) -> bool {
        (self.rule_hot_mask & RULE_HOT_TRADING_POST) != 0
    }

    #[inline]
    pub(crate) fn for_each_rule_in_range(
        &self,
        start: &str,
        end_excl: &str,
        mut f: impl FnMut(&str, i64),
    ) {
        for (k, &v) in self.rules.range::<str, _>((
            std::ops::Bound::Included(start),
            std::ops::Bound::Excluded(end_excl),
        )) {
            f(k.as_str(), v);
        }
    }

    #[inline]
    pub(crate) fn has_rule_in_range(&self, start: &str, end_excl: &str) -> bool {
        self.rules
            .range::<str, _>((
                std::ops::Bound::Included(start),
                std::ops::Bound::Excluded(end_excl),
            ))
            .next()
            .is_some()
    }

    /// Every tally, rules' and agents' together, in key order.
    pub fn iter(&self) -> std::vec::IntoIter<(&String, &i64)> {
        let mut all: Vec<(&String, &i64)> = self.rules.iter().chain(self.notes.iter()).collect();
        all.sort();
        all.into_iter()
    }

    /// Every key, rules' and agents' together, in order.
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.iter().map(|(key, _)| key)
    }

    /// Every value, in key order.
    pub fn values(&self) -> impl Iterator<Item = &i64> {
        self.iter().map(|(_, value)| value)
    }

    /// The tallies the rules keep: the part of this map that is the world.
    pub fn rules(&self) -> &BTreeMap<String, i64> {
        &self.rules
    }

    /// The stock agents' own notes.
    pub fn notes(&self) -> &BTreeMap<String, i64> {
        &self.notes
    }
}

impl<'a> IntoIterator for &'a Counters {
    type Item = (&'a String, &'a i64);
    type IntoIter = std::vec::IntoIter<(&'a String, &'a i64)>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl std::ops::Index<&str> for Counters {
    type Output = i64;

    fn index(&self, key: &str) -> &i64 {
        self.get(key).expect("no such counter")
    }
}

impl std::ops::Index<&String> for Counters {
    type Output = i64;

    fn index(&self, key: &String) -> &i64 {
        self.get(key).expect("no such counter")
    }
}

impl FromIterator<(String, i64)> for Counters {
    fn from_iter<I: IntoIterator<Item = (String, i64)>>(entries: I) -> Counters {
        let mut counters = Counters::default();
        for (key, value) in entries {
            counters.insert(key, value);
        }
        counters
    }
}

impl Serialize for Counters {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.len()))?;
        for (key, value) in self.iter() {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Counters {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Counters, D::Error> {
        Ok(BTreeMap::<String, i64>::deserialize(deserializer)?
            .into_iter()
            .collect())
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Player {
    pub id: usize,
    pub civ: String,
    /// Pre-game multiplayer team. Missing in old saves means free-for-all.
    #[serde(default)]
    pub team: Option<usize>,
    pub techs: BTreeSet<Name>,
    pub research: Option<String>,
    pub research_progress: f64,
    pub research_overflow: f64,
    pub civics: BTreeSet<Name>,
    pub civic: Option<String>,
    pub civic_progress: f64,
    pub civic_overflow: f64,
    pub gold: f64,
    /// Net recurring Gold budget from the most recently processed turn,
    /// including active Gold-per-turn deals and all modeled maintenance.
    #[serde(default)]
    pub gold_per_turn: f64,
    /// Empire-wide Amenity loss while the treasury is empty and the recurring
    /// budget is negative: one per complete 10 Gold of deficit.
    #[serde(default)]
    pub bankruptcy_amenity_penalty: i64,
    /// Extra weight this empire's governors put on food when assigning
    /// citizens, added to `citizen_strategy`'s food appetite.
    ///
    /// Per **player**, not per game, because `ai_eval` is seat-mirrored: both
    /// arms play the same map, so anything global cannot be a treatment arm.
    /// Zero is the shipped behaviour and old saves default to it. Nothing in
    /// the engine sets this — an agent does, which is the point: citizen
    /// assignment is the one city-level decision no player, human or AI, can
    /// currently express.
    #[serde(default)]
    pub citizen_food_bias: f64,
    /// What this empire's plan asks of each of its cities, keyed by city id.
    ///
    /// The per-city counterpart of `citizen_food_bias`, and for the same
    /// reason: it is per **player** so `ai_eval`'s seat-mirrored arms can
    /// differ on one map. An empty map is the shipped behaviour and old saves
    /// default to it. Nothing in the engine writes this — an agent does, once
    /// per turn, and stale entries for cities it no longer owns are harmless
    /// because the governor only ever looks up cities that exist.
    #[serde(default)]
    pub city_directives: BTreeMap<u32, CityDirective>,
    /// Tiles a seat has placed a citizen on by hand, keyed by city id.
    ///
    /// Civilization VI lets a player lock a citizen to a tile; the governor
    /// then places everyone else around it. A locked citizen is seated first
    /// and no later pass moves it, including the one that covers consumption:
    /// a player who locks a city into starving has been obeyed, as in that
    /// game. Empty is the shipped behaviour, which is every AI seat and every
    /// old save. Nothing in the engine writes this.
    #[serde(default)]
    pub citizen_locks: CowMap<u32, BTreeSet<Pos>>,
    /// Citizens a seat has placed in a district's specialist slots by hand:
    /// city id, then district family, then how many. The governor seats them
    /// first, as it does a citizen placed on a tile, and never moves them.
    /// Empty is the shipped behaviour and nothing in the engine writes it.
    #[serde(default)]
    pub specialist_locks: CowMap<u32, BTreeMap<String, usize>>,
    /// The seat's own yield focus for each city, added to the governor's
    /// appetites after everything else.
    ///
    /// It is kept apart from `city_directives` on purpose. An agent rebuilds
    /// that whole map every turn it plays, so a focus a person set there was
    /// erased the first time they handed the seat to auto-play. This one is
    /// written only by the played seat and nobody clears it but them.
    #[serde(default)]
    pub citizen_focus: CowMap<u32, Yields>,
    pub faith: f64,
    /// Gathering Storm strategic-resource stockpiles. Luxuries remain copy
    /// based and are intentionally not represented here.
    #[serde(default)]
    pub strategic_resources: BTreeMap<Name, f64>,
    /// Combat Strength each unit burning the resource loses to the last fuel
    /// bill, 20 when none of it was paid. See `game/fuel_shortage.rs`.
    #[serde(default)]
    pub strategic_resource_shortages: CowMap<Name, i32>,
    /// Power actually allocated to each owned city at the start of this
    /// player's current turn, after renewable generation and fuel burning.
    #[serde(default)]
    pub city_power: CowMap<u32, f64>,
    /// Fuel consumed by power plants on the current turn, for observation and
    /// deterministic save/replay diagnostics.
    #[serde(default)]
    pub power_fuel_consumed: CowMap<String, f64>,
    /// Cumulative CO2 emitted by this civilization's power generation.
    #[serde(default)]
    pub co2_emissions: f64,
    /// The CO2 this civilization emitted on its own last turn: strategic
    /// resource upkeep and power-plant fuel, what `co2_emissions` grew by.
    /// The Climate Accords score a member against the biggest polluter's
    /// (`CompetitionScoreSource::Co2BelowThePolluter`).
    #[serde(default)]
    pub co2_this_turn: f64,
    pub explored: crate::explored_set::ExploredSet,
    /// Whether this civilization's own knowledge has ever run the whole way
    /// round the world — see [`Game::update_world_lap`]. Once a people have
    /// been around they know the shape they live on; until then they do not,
    /// and their chart says so.
    #[serde(default)]
    pub went_around: bool,
    /// Longitude bands already covered by this civilization's explored ground —
    /// see [`Game::update_world_lap`]. A running accumulation over `explored`,
    /// so each tile is classified once as it leaves the fog instead of the
    /// whole explored set being rescanned on every visibility refresh. Empty
    /// means not yet accumulated; the next lap check rebuilds it from
    /// `explored`, which also migrates saves from before the cache existed.
    /// Cleared once the lap closes, because the answer can never change back.
    #[serde(default)]
    pub lap_bands: CowSet<u32>,
    /// Every seat this civilization has made contact with, and never forgets.
    /// A world is full of empires nobody has met yet; until a unit or a city
    /// of theirs has actually been seen, they are not on anybody's ledger,
    /// which is why this is knowledge held per seat rather than a fact about
    /// the world. Barbarians are nobody's acquaintance and are left out.
    #[serde(default)]
    pub met: BTreeSet<usize>,
    /// City-states this seat first met while at war with them. Such a one never
    /// shows its Suzerain what it sees, after the peace either: in complete
    /// live Deity games none of 32 spells as Suzerain of one did, and all 282
    /// of the others did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub met_at_war: Vec<usize>,
    pub alive: bool,
    pub is_minor: bool,
    #[serde(default)]
    pub is_barbarian: bool,
    /// The one non-playable Free Cities seat. It is minor/barbarian for
    /// victory and diplomacy filtering, but follows its own Loyalty rules.
    #[serde(default)]
    pub is_free_city: bool,
    #[serde(default)]
    pub government: Option<String>,
    /// Every form of government this civilization has already run. Trying one
    /// for the first time is free; the people remember the rest, and going
    /// back to one of them costs Anarchy.
    #[serde(default)]
    pub past_governments: CowSet<String>,
    /// The most recent Tier 1 government, fixed once the first tier of the
    /// Government Plaza is built. The building can finish under a later tier.
    #[serde(default)]
    pub tier_one_government: Option<Name>,
    #[serde(default)]
    pub tier_one_legacy_unlocked: bool,
    /// The same pair for the second and third tiers.
    #[serde(default)]
    pub tier_two_government: Option<Name>,
    #[serde(default)]
    pub tier_two_legacy_unlocked: bool,
    #[serde(default)]
    pub tier_three_government: Option<Name>,
    #[serde(default)]
    pub tier_three_legacy_unlocked: bool,
    /// The government that takes power when Anarchy ends.
    #[serde(default)]
    pub pending_government: Option<String>,
    /// Turns of Anarchy still to serve. Zero when the empire is governed.
    #[serde(default)]
    pub anarchy_turns: u32,
    #[serde(default)]
    pub policies: BTreeSet<Name>,
    /// What prices the next change of policy cards.
    #[serde(default, skip_serializing_if = "PolicyClock::is_unset")]
    pub policy_clock: PolicyClock,
    /// Runtime modifier bundles attached directly to this player. World
    /// Congress and mod-defined systems use this for Civ VI's
    /// `ATTACH_MODIFIER_TO_PLAYERTYPE`; the IDs resolve through
    /// `rules.modifiers` and survive save/load.
    #[serde(default)]
    pub attached_modifiers: CowSet<String>,
    #[serde(default)]
    pub influence: f64,
    #[serde(default)]
    pub envoys_free: i64,
    #[serde(default)]
    pub gpp: BTreeMap<String, f64>, // great person points by type
    #[serde(default)]
    pub gp_claimed: CowMap<String, i64>,
    /// IDs of named Great People recruited from the global market.
    #[serde(default)]
    pub great_people: Vec<String>,
    #[serde(default)]
    pub pantheon: Option<String>,
    #[serde(default)]
    pub religion: Option<String>,
    #[serde(default)]
    pub holy_city: Option<u32>,
    #[serde(default)]
    pub religion_beliefs: Vec<Name>,
    /// Optional Secret Societies game-mode membership. The three society
    /// replacement buildings in this ruleset are gated by this choice.
    #[serde(default)]
    pub secret_society: Option<String>,
    #[serde(default)]
    pub prophet_pending: bool,
    /// What the district discount counts, as of the last technology or civic.
    /// `None` on a board that has completed neither since it was set up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub district_tally: Option<DistrictTally>,
    /// Districts finished in the turn processing under way.
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub districts_finished_now: u16,
    #[serde(default)]
    pub era_score: i64,
    #[serde(default)]
    pub era_score_baseline: i64,
    #[serde(default)]
    pub normal_age_threshold: i64,
    #[serde(default)]
    pub golden_age_threshold: i64,
    #[serde(default)]
    pub dedications: BTreeSet<String>,
    #[serde(default)]
    pub dedication_choices: usize,
    /// How often each Dedication trigger has fired for this civilization since
    /// the current age began, counted whether or not it was dedicated. A
    /// Dedication is a bet on your own behaviour, so the only honest estimate
    /// of what one would pay is what the behaviour it names actually did.
    #[serde(default)]
    pub era_triggers: CowMap<String, i64>,
    /// `era_triggers` as it stood when the last age ended — the evidence a
    /// civilization has in hand at the moment it must dedicate the next one.
    #[serde(default)]
    pub last_era_triggers: BTreeMap<String, i64>,
    /// Cities this civilization's religion has taken at least once, so
    /// Exodus of the Evangelists pays only for the first conversion of each.
    #[serde(default)]
    pub converted_cities: CowSet<u32>,
    #[serde(default)]
    pub discovered_natural_wonders: CowSet<Name>,
    #[serde(default)]
    pub governors: Vec<u32>, // city ids with an established governor
    #[serde(default)]
    pub governor_roster: SpecMap<GovernorState>,
    #[serde(default)]
    pub governor_titles_spent: usize,
    #[serde(default)]
    pub grievances: CowMap<usize, f64>,
    /// Last agenda stance this leader announced about each rival: -1 disdain,
    /// 0 indifference, 1 approval. Only changes are worth reporting.
    #[serde(default)]
    pub agenda_view: CowMap<usize, i8>,
    #[serde(default)]
    pub denounced_until: CowMap<usize, u32>,
    /// Start turns are kept separately from expiry so the five-turn Formal
    /// War wait is exact at every game speed and not inferred from a
    /// remaining-duration heuristic.  Older saves use the old safe fallback.
    #[serde(default)]
    pub denounced_since: CowMap<usize, u32>,
    #[serde(default)]
    pub friends_until: CowMap<usize, u32>,
    #[serde(default)]
    pub open_borders_until: CowMap<usize, u32>,
    #[serde(default)]
    pub alliances: CowMap<usize, AllianceState>,
    /// Outgoing Delegations or Resident Embassies, keyed by the leader that
    /// received them.
    #[serde(default)]
    pub diplomatic_missions: CowMap<usize, DiplomaticMission>,
    /// Promises this civilization made, grouped by the civilization that
    /// asked for them and then by promise kind.
    #[serde(default)]
    pub promises: CowMap<usize, BTreeMap<String, u32>>,
    /// Conduct by other leaders that makes one of the Discuss-promise
    /// requests available to this civilization.  The outer key is the
    /// offending leader and the inner key is the promise kind.
    #[serde(default)]
    pub diplomatic_incidents: CowMap<usize, BTreeMap<String, DiplomaticIncident>>,
    /// A promise broken against each requester remains usable as the trigger
    /// for a War of Retribution for the standard 30-turn window.
    #[serde(default)]
    pub broken_promises_until: CowMap<usize, u32>,
    /// Spendable Diplomatic Favor. A save written before favor was its own
    /// field has no such key and reads as NaN, which is how the loader tells
    /// a pre-trade save (migrate from the lifetime `counters` tally) from a
    /// seat that has simply spent everything (`From<GameSer> for Game`).
    #[serde(default = "favor_absent_from_save")]
    pub diplomatic_favor: f64,
    /// War Weariness points this civilization holds against each enemy
    /// civilization (`game/war_weariness.rs`). A save from before they were
    /// kept apart loads with none.
    #[serde(default)]
    pub war_weariness_by_enemy: CowMap<usize, f64>,
    /// What finished Emergencies left it with (`game/emergencies.rs`).
    #[serde(default, skip_serializing_if = "EmergencyMarks::is_empty")]
    pub emergency_marks: EmergencyMarks,
    /// Ages already lived through. `THRESHOLD_SHIFT_PER_PAST_DARK_AGE` is -5
    /// and `_PER_PAST_GOLDEN_AGE` is +5, so a civilization that has struggled
    /// finds the next Normal Age easier to reach and one that has prospered
    /// finds it harder.
    #[serde(default)]
    pub past_dark_ages: i64,
    #[serde(default)]
    pub past_golden_ages: i64,
    #[serde(default)]
    pub dvp: i64, // diplomatic victory points
    #[serde(default = "normal_age")]
    pub age: String,
    #[serde(default)]
    pub culture_lifetime: f64,
    #[serde(default)]
    pub tourism_lifetime: f64,
    /// One-time Tourism pressure aimed at a specific civilization, chiefly
    /// from Rock Band concerts. `tourism_lifetime` remains the public total;
    /// this ledger prevents directed bursts from affecting every rival.
    #[serde(default)]
    pub targeted_tourism: CowMap<usize, f64>,
    /// Adjusted one-time grants before first contact, kept apart from old
    /// saves' passive pressure on unmet seats. Moved into the regular ledger
    /// when the source meets that target.
    #[serde(default, skip_serializing_if = "CowMap::is_empty")]
    pub pre_contact_tourism_pressure: CowMap<usize, f64>,
    /// Lifetime Tourism pressure after per-civilization international
    /// modifiers. Entries are accumulated when Tourism is generated, so a
    /// later border, route, religion, or government change is not retroactive.
    /// Missing entries use the legacy lifetime totals for save compatibility.
    #[serde(default)]
    pub tourism_pressure: CowMap<usize, f64>,
    /// Portion of lifetime Tourism produced by Relics and controlled Holy
    /// Cities. Enlightenment and Cristo Redentor apply only to this portion.
    #[serde(default)]
    pub religious_tourism_lifetime: f64,
    /// Completed one-time space-race projects.
    #[serde(default)]
    pub science_projects: BTreeSet<String>,
    /// Light-years travelled after launching the Exoplanet Expedition.
    #[serde(default)]
    pub exoplanet_distance: f64,
    /// Which world the expedition was aimed at, by id in [`EXOPLANET_TARGETS`].
    /// Set once, when the expedition launches, from what had been surveyed by
    /// then; `None` until then, and on a save written before targets existed.
    #[serde(default)]
    pub exoplanet_target: Option<String>,
    /// Where this civilization's mass drivers put their slugs down: a tile in
    /// its own territory, standing until it names another. `None` means the
    /// drivers are built but nothing has been aimed, and nothing falls.
    #[serde(default)]
    pub mass_driver_site: Option<Pos>,
    /// Which of the Moon's ores those drivers are mining. Set with the site,
    /// by the same order, because a driver aimed at nothing in particular is
    /// not a state worth having.
    #[serde(default)]
    pub mass_driver_ore: Option<Name>,
    /// Drivers that threw their slug at something this turn instead of
    /// delivering it. Reset at the start of every turn.
    #[serde(default)]
    pub mass_driver_shots: i64,
    #[serde(default)]
    pub envoys: Vec<(usize, i64)>, // (city-state pid, envoys placed)
    /// Named tallies: the rules' (goody huts claimed, great works, project
    /// effects, ...) and, stored apart, the stock agents' own notes. See
    /// [`Counters`].
    #[serde(default)]
    pub counters: Counters,
    /// Every great work as an object with its creating era and creator, kept
    /// in lockstep with the ``great_work:*`` counters. Theming reads these.
    #[serde(default)]
    pub great_work_pieces: Vec<GreatWorkPiece>,
    /// The quest each met city-state is currently asking this civilization
    /// for, keyed by the city-state's seat. Per pair, not per city-state.
    #[serde(default)]
    pub quests: BTreeMap<usize, crate::game::quests::CityStateQuest>,
    /// On a city-state: the Suzerain now paying for its army, and the turn
    /// that contract ends. It runs its full term even when every hired unit
    /// has died, and no second one starts before then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levy_contract: Option<(usize, u32)>,
    #[serde(default)]
    pub boosted_techs: BTreeSet<Name>,
    /// Science waiting on technologies that are not under study: a Eureka's,
    /// and what was worked before the player turned to another. Old saves only
    /// recorded the set of Eurekas above.
    #[serde(default, skip_serializing_if = "CowMap::is_empty")]
    pub banked_eurekas: CowMap<Name, f64>,
    #[serde(default)]
    pub boosted_civics: BTreeSet<Name>,
    /// Culture waiting on civics that are not under study, the same way.
    /// Older saves carry only the boost flag.
    #[serde(default, skip_serializing_if = "CowMap::is_empty")]
    pub banked_inspirations: CowMap<Name, f64>,
    /// What this seat has seen, what it has done and what a host reported
    /// about it: none of it is read by the rules (`docs/CORE_STATE.md`), so
    /// none of it is the world. One shared pointer that a fork copies only if
    /// it writes; saved flat under the old names, and every field still reads
    /// as `player.remembered_tiles` through `Deref`.
    #[serde(flatten)]
    pub aside: SharedAside,
}

impl Player {
    /// A full civilization: not a city-state, the Barbarians or the Free Cities.
    pub fn is_major(&self) -> bool {
        !self.is_minor && !self.is_barbarian && !self.is_free_city
    }

    /// A city-state. The Barbarians and the Free Cities are minor seats too,
    /// and the Free Cities seat is also marked barbarian.
    pub fn is_city_state(&self) -> bool {
        self.is_minor && !self.is_barbarian
    }

    fn new(id: usize, civ: &str, is_minor: bool) -> Player {
        Player {
            id,
            civ: civ.to_string(),
            team: None,
            techs: BTreeSet::new(),
            research: None,
            research_progress: 0.0,
            research_overflow: 0.0,
            civics: BTreeSet::new(),
            civic: None,
            civic_progress: 0.0,
            civic_overflow: 0.0,
            gold: 0.0,
            gold_per_turn: 0.0,
            bankruptcy_amenity_penalty: 0,
            citizen_food_bias: 0.0,
            city_directives: BTreeMap::new(),
            citizen_locks: CowMap::new(),
            specialist_locks: CowMap::new(),
            citizen_focus: CowMap::new(),
            faith: 0.0,
            strategic_resources: BTreeMap::new(),
            strategic_resource_shortages: CowMap::new(),
            city_power: CowMap::new(),
            power_fuel_consumed: CowMap::new(),
            co2_emissions: 0.0,
            co2_this_turn: 0.0,
            explored: Default::default(),
            aside: SharedAside::default(),
            went_around: false,
            lap_bands: CowSet::new(),
            met: BTreeSet::new(),
            alive: true,
            is_minor,
            is_barbarian: false,
            is_free_city: false,
            government: None,
            past_governments: CowSet::new(),
            tier_one_government: None,
            tier_one_legacy_unlocked: false,
            tier_two_government: None,
            tier_two_legacy_unlocked: false,
            tier_three_government: None,
            tier_three_legacy_unlocked: false,
            pending_government: None,
            anarchy_turns: 0,
            policies: BTreeSet::new(),
            policy_clock: PolicyClock::default(),
            attached_modifiers: CowSet::new(),
            influence: 0.0,
            envoys_free: 0,
            gpp: BTreeMap::new(),
            gp_claimed: CowMap::new(),
            great_people: Vec::new(),
            pantheon: None,
            religion: None,
            holy_city: None,
            religion_beliefs: Vec::new(),
            secret_society: None,
            prophet_pending: false,
            district_tally: None,
            districts_finished_now: 0,
            era_score: 0,
            era_score_baseline: 0,
            normal_age_threshold: 12,
            golden_age_threshold: 26,
            dedications: BTreeSet::new(),
            dedication_choices: 0,
            era_triggers: CowMap::new(),
            last_era_triggers: BTreeMap::new(),
            converted_cities: CowSet::new(),
            discovered_natural_wonders: CowSet::new(),
            governors: Vec::new(),
            governor_roster: SpecMap::new(),
            governor_titles_spent: 0,
            grievances: CowMap::new(),
            agenda_view: CowMap::new(),
            denounced_until: CowMap::new(),
            denounced_since: CowMap::new(),
            friends_until: CowMap::new(),
            open_borders_until: CowMap::new(),
            alliances: CowMap::new(),
            diplomatic_missions: CowMap::new(),
            promises: CowMap::new(),
            diplomatic_incidents: CowMap::new(),
            broken_promises_until: CowMap::new(),
            diplomatic_favor: 0.0,
            war_weariness_by_enemy: CowMap::new(),
            emergency_marks: EmergencyMarks::default(),
            past_dark_ages: 0,
            past_golden_ages: 0,
            dvp: 0,
            age: "normal".to_string(),
            culture_lifetime: 0.0,
            tourism_lifetime: 0.0,
            targeted_tourism: CowMap::new(),
            pre_contact_tourism_pressure: CowMap::new(),
            tourism_pressure: CowMap::new(),
            religious_tourism_lifetime: 0.0,
            science_projects: BTreeSet::new(),
            exoplanet_distance: 0.0,
            exoplanet_target: None,
            mass_driver_site: None,
            mass_driver_ore: None,
            mass_driver_shots: 0,
            envoys: Vec::new(),
            met_at_war: Vec::new(),
            counters: Counters::default(),
            great_work_pieces: Vec::new(),
            quests: BTreeMap::new(),
            levy_contract: None,
            boosted_techs: BTreeSet::new(),
            banked_eurekas: CowMap::new(),
            boosted_civics: BTreeSet::new(),
            banked_inspirations: CowMap::new(),
        }
    }
}

// ------------------------------------------------------------------- actions

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Move {
        unit: u32,
        to: Pos,
    },
    MoveTo {
        unit: u32,
        to: Pos,
    },
    /// Exchange two adjacent units of one player. Civilization VI offers this
    /// wherever a unit's move would end on a friendly unit of its own layer:
    /// the pair trades hexes and each pays the entry cost of the tile it takes.
    /// It is how a damaged front-liner is pulled out of contact for the healthy
    /// unit behind it without either of them leaving the line.
    Swap {
        unit: u32,
        other: u32,
    },
    Attack {
        unit: u32,
        target: Pos,
    },
    Ranged {
        unit: u32,
        target: Pos,
    },
    FoundCity {
        unit: u32,
    },
    Improve {
        unit: u32,
        improvement: Name,
    },
    /// Retire the currently available Great Merchant to upgrade an Industry.
    FoundCorporation {
        pos: Pos,
    },
    /// Products are movable economic Great Works. Equal-resource Products are
    /// interchangeable, so the resource ID is a stable save/replay handle.
    MoveProduct {
        from: u32,
        to: u32,
        product: Name,
    },
    ContributeProject {
        unit: u32,
        city: u32,
    },
    /// Spend one charge for 20% of an active district for an Aztec Builder.
    /// Military Engineers can contribute to Aqueducts, Dams, and Canals
    /// (20%, or 40% for England's Workshop of the World).
    ContributeDistrict {
        unit: u32,
        city: u32,
    },
    PerformConcert {
        unit: u32,
    },
    /// Pay Gold to turn an obsolete unit into its successor, keeping its
    /// experience and same-class promotions.
    UpgradeUnit {
        unit: u32,
    },
    /// Disband one of our own units. The bridge sends the host
    /// `UNITCOMMAND_DELETE`; `bankruptcy-exits-the-drain` uses it to choose
    /// which units go before the host's bankruptcy takes the costliest.
    DisbandUnit {
        unit: u32,
    },
    Pillage {
        unit: u32,
    },
    RepairImprovement {
        unit: u32,
    },
    /// Spend one build charge to end the fallout on the unit's own tile.
    ClearContamination {
        unit: u32,
    },
    CoastalRaid {
        unit: u32,
        target: Pos,
    },
    AirRebase {
        unit: u32,
        to: Pos,
    },
    AirStrike {
        unit: u32,
        target: Pos,
    },
    /// Bomber mission that pillages one improvement, district, or building
    /// layer without collecting the normal ground-unit plunder reward.
    AirPillage {
        unit: u32,
        target: Pos,
    },
    /// Spec Ops and jet aircraft bypass a military escort to deal the stock
    /// fixed 65 damage to a support unit in the target formation.
    PriorityTarget {
        unit: u32,
        target: Pos,
    },
    AirPatrol {
        unit: u32,
        to: Pos,
    },
    Produce {
        city: u32,
        item: Item,
    },
    Buy {
        city: u32,
        unit: Name,
        /// Zero buys a normal unit; one and two buy a Corps/Fleet or
        /// Army/Armada directly. Missing fields in older saves remain normal.
        #[serde(default)]
        formation: u8,
        #[serde(default = "gold_s")]
        currency: String,
    },
    BuyBuilding {
        city: u32,
        building: Name,
        #[serde(default = "gold_s")]
        currency: String,
    },
    BuyDistrict {
        city: u32,
        district: Name,
        pos: Pos,
        #[serde(default = "gold_s")]
        currency: String,
    },
    /// Purchase one neutral plot for a city. `cost` is the quoted price sent
    /// to clients; applying the action always recomputes it from live state.
    BuyPlot {
        city: u32,
        pos: Pos,
        #[serde(default)]
        cost: f64,
    },
    Research {
        tech: Name,
    },
    Civic {
        civic: Name,
    },
    DeclareWar {
        player: usize,
    },
    DeclareWarWithCasusBelli {
        player: usize,
        casus_belli: String,
    },
    MakePeace {
        player: usize,
    },
    Denounce {
        player: usize,
    },
    /// Pay 10 Gold to establish an individual Delegation, gaining one level
    /// of diplomatic visibility and a small relationship bonus.
    SendDelegation {
        player: usize,
    },
    /// Diplomatic Service replaces an existing Delegation with a 25-Gold
    /// Resident Embassy; the two visibility sources never stack.
    SendEmbassy {
        player: usize,
    },
    /// Always refused: Gathering Storm deletes `DIPLOACTION_DEFENSIVE_PACT`, for
    /// an Alliance is one. Saved games hold every order given, and those of
    /// before 2026-12-24 can hold this one.
    ProposeDefensivePact {
        player: usize,
    },
    /// Invite one civilization to declare a Foreign Trade joint war against a
    /// third party if it accepts the ordinary timed proposal.
    ProposeJointWar {
        player: usize,
        target: usize,
    },
    /// Ask a leader to promise not to repeat one of the actionable diplomatic
    /// offences.  The recipient answers with the normal deal accept/reject
    /// actions, preserving one response surface for people and agents.
    RequestPromise {
        player: usize,
        promise: String,
    },
    /// Demand an immediate lump-sum Gold payment.  As in Civ VI, refusing a
    /// demand is itself a relationship event rather than an invalid trade.
    DemandGold {
        player: usize,
        gold: f64,
    },
    ProposeDeal {
        player: usize,
        #[serde(default)]
        give_gold: f64,
        #[serde(default, skip_serializing_if = "is_zero_f64")]
        give_gpt: f64,
        #[serde(default)]
        request_gold: f64,
        #[serde(default)]
        open_borders: bool,
        #[serde(default)]
        friendship: bool,
        #[serde(default)]
        peace: bool,
        #[serde(default)]
        alliance: Option<String>,
    },
    AcceptDeal {
        deal: u32,
    },
    RejectDeal {
        deal: u32,
    },
    Trade {
        player: usize,
        offer: Box<DealItems>,
        request: Box<DealItems>,
    },
    CongressVote {
        resolution: Name,
        choice: String,
        votes: u32,
    },
    /// Pay 30 Favor to put a waiting request to a Special Session.
    CallSpecialSession {
        request: u32,
    },
    AssignSpy {
        spy: u32,
        city: u32,
    },
    SpyMission {
        spy: u32,
        mission: String,
        target: Pos,
    },
    PromoteSpy {
        spy: u32,
        promotion: Name,
    },
    ChooseDedication {
        dedication: Name,
    },
    Fortify {
        unit: u32,
    },
    Promote {
        unit: u32,
        promotion: Name,
    },
    Upgrade {
        unit: u32,
        to: String,
    },
    CombineUnits {
        unit: u32,
        with: u32,
    },
    LinkUnits {
        unit: u32,
        with: u32,
    },
    UnlinkUnits {
        unit: u32,
    },
    Government {
        government: Name,
    },
    SlotPolicy {
        policy: Name,
    },
    UnslotPolicy {
        policy: Name,
    },
    TradeRoute {
        unit: u32,
        city: u32,
    },
    /// End the enemy Trade Routes whose Traders are on this unit's tile, for
    /// Gold: Civilization VI's `UNITCOMMAND_PLUNDER_TRADE_ROUTE`.
    PlunderTradeRoute {
        unit: u32,
    },
    /// Move an idle Trader to another of this player's cities, whatever the
    /// distance, for the rest of its turn: Civilization VI's
    /// `UNITOPERATION_TELEPORT_TO_CITY`.
    TransferTrader {
        unit: u32,
        city: u32,
    },
    SendEnvoy {
        player: usize,
    },
    LevyMilitary {
        player: usize,
    },
    RecruitGreatPerson {
        kind: String,
    },
    PatronizeGreatPerson {
        kind: String,
        #[serde(default = "gold_s")]
        currency: String,
    },
    ChoosePantheon {
        belief: Name,
    },
    ChooseSecretSociety {
        society: Name,
    },
    AssignGovernor {
        city: u32,
    },
    AppointGovernor {
        governor: Name,
        city: u32,
    },
    ReassignGovernor {
        governor: Name,
        city: u32,
    },
    PromoteGovernor {
        governor: Name,
        promotion: Name,
    },
    FoundReligion {
        follower: Name,
        founder: Name,
    },
    Spread {
        unit: u32,
    },
    TheologicalAttack {
        unit: u32,
        target: Pos,
    },
    CondemnHeretic {
        unit: u32,
        target_unit: u32,
    },
    HealReligious {
        unit: u32,
    },
    RemoveHeresy {
        unit: u32,
    },
    LaunchInquisition {
        unit: u32,
    },
    EvangelizeBelief {
        unit: u32,
        belief: Name,
    },
    ConvertBarbarians {
        unit: u32,
    },
    CityStrike {
        city: u32,
        target: Pos,
    },
    /// Launch a stockpiled nuclear or thermonuclear device at a revealed tile,
    /// from a working Missile Silo of the named city or from any `wmd_capable`
    /// unit in reach. See [`Game::wmd_platforms`] for what reaches how far.
    WmdStrike {
        city: u32,
        target: Pos,
        thermonuclear: bool,
    },
    /// Point every mass driver on the Moon at one ore and one landing site in
    /// your own territory. A standing order: it holds until it is given again,
    /// and until it is given nothing falls.
    AimMassDriver {
        site: Pos,
        ore: Name,
    },
    /// Throw one slug at a revealed tile instead of landing it as cargo. It
    /// costs one unit of the aimed ore out of the stockpile — the slug is the
    /// metal — and one driver's turn.
    MassDriverStrike {
        target: Pos,
    },
    /// A Military Engineer lays a Railroad on its tile: engineer-built
    /// only, no build charge, 1 Iron and 1 Coal from the stockpile per
    /// tile (Routes_XP2 and Route_ResourceCosts).
    BuildRailroad {
        unit: u32,
    },
    EncampmentStrike {
        city: u32,
        target: Pos,
    },
    DistrictStrike {
        city: u32,
        source: Pos,
        target: Pos,
    },
    KeepCity {
        city: u32,
    },
    RazeCity {
        city: u32,
    },
    LiberateCity {
        city: u32,
    },
    EndTurn,
}

impl Action {
    /// Whether this is a decision of the empire game rather than of the
    /// fighting — a technology or civic to study, a government to form, a
    /// deal to strike, a ballot to cast, an envoy, a governor, a religion.
    ///
    /// A Tactics arena is decided by the fighting and by nothing else, so
    /// none of these exist there: they are not enumerated for any seat and
    /// [`Game::apply`] refuses them, so a player on an arena is never asked
    /// for anything but orders and an AI that would choose its own research
    /// or sue for its own peace gets the same answer. Research on an arena
    /// is a pace the engine keeps for both sides alike
    /// (`Game::arena_auto_research`), and a captured city is simply kept
    /// (`Game::capture_city`) rather than put to its captor.
    ///
    /// Orders — moving, attacking, fortifying, promoting, upgrading, forming
    /// a corps, striking from a city — stay, as does what a city may build
    /// when the arena grants the Production to build it with.
    pub fn off_the_battlefield(&self) -> bool {
        matches!(
            self,
            Action::Research { .. }
                | Action::Civic { .. }
                | Action::DeclareWar { .. }
                | Action::DeclareWarWithCasusBelli { .. }
                | Action::MakePeace { .. }
                | Action::Denounce { .. }
                | Action::SendDelegation { .. }
                | Action::SendEmbassy { .. }
                | Action::ProposeDefensivePact { .. }
                | Action::ProposeJointWar { .. }
                | Action::RequestPromise { .. }
                | Action::DemandGold { .. }
                | Action::ProposeDeal { .. }
                | Action::AcceptDeal { .. }
                | Action::RejectDeal { .. }
                | Action::Trade { .. }
                | Action::CongressVote { .. }
                | Action::CallSpecialSession { .. }
                | Action::AssignSpy { .. }
                | Action::SpyMission { .. }
                | Action::PromoteSpy { .. }
                | Action::ChooseDedication { .. }
                | Action::Government { .. }
                | Action::SlotPolicy { .. }
                | Action::UnslotPolicy { .. }
                | Action::TradeRoute { .. }
                | Action::TransferTrader { .. }
                | Action::SendEnvoy { .. }
                | Action::LevyMilitary { .. }
                | Action::RecruitGreatPerson { .. }
                | Action::PatronizeGreatPerson { .. }
                | Action::ChoosePantheon { .. }
                | Action::ChooseSecretSociety { .. }
                | Action::AssignGovernor { .. }
                | Action::AppointGovernor { .. }
                | Action::ReassignGovernor { .. }
                | Action::PromoteGovernor { .. }
                | Action::FoundReligion { .. }
                | Action::FoundCorporation { .. }
                | Action::MoveProduct { .. }
        )
    }
}

fn gold_s() -> String {
    "gold".to_string()
}

// --------------------------------------------------------------------- game

/// One thing that happened to one civilization, in the order it happened.
///
/// Unciv keeps a categorized notification list per civilization, with each
/// entry able to point at the tile it concerns; it turns out to be the piece
/// that makes both a spectator and an agent able to say *why* the board
/// changed rather than only *that* it changed. Ours is the same idea reduced
/// to data: the GUI renders it as a log, and `obs` hands it to agents.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub turn: u32,
    /// The civilization this happened to. Events are visible only to them.
    pub player: usize,
    /// One of [`EVENT_CATEGORIES`]. `Nuclear` is deliberately its own category
    /// rather than a flavour of `War`: it is the only one a client is expected
    /// to give a distinct icon and a place at the top of the log.
    pub category: String,
    pub text: String,
    /// Where to look, when there is somewhere to look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<Pos>,
    /// Too consequential to let scroll past. Set for the handful of events
    /// whose category does not already say so — a detonation is `War`, like a
    /// unit upgrade.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub important: bool,
}

/// Every category [`Event`] can carry.
///
/// This is a vocabulary, not a hint: the browser's event log offers a filter
/// per kind, and a kind gathers categories, so a category nothing on the
/// client claims is an entry a reader can see in the combined log and never
/// reach by asking a narrower question. `browser_lets_an_observer_narrow_the_
/// two_chronicles` in `server.rs` checks this list against the client's
/// grouping, so adding one here without grouping it there fails the build.
/// `Game::note` asserts membership in debug builds, which is what catches a
/// category invented at a call site and declared nowhere.
///
/// `Faith` is currently written only by the browser, which files a religion
/// being founded under it. It stays declared because the classification is
/// shared: the log the reader sees is fed from both sides.
pub const EVENT_CATEGORIES: [&str; 11] = [
    "General",
    "World",
    "Cities",
    "War",
    "Nuclear",
    "Science",
    "Culture",
    "Faith",
    "People",
    "Diplomacy",
    "CityState",
];

/// Events older than this are dropped, oldest first. Long games are long.
const EVENT_LIMIT: usize = 2_000;

/// How many longitudes a globe is cut into when asking whether a people have
/// been round it — ten degrees apiece. Coarse enough that a ship crossing a
/// band cannot pass through without seeing it, fine enough that a lap is a
/// lap. A cylinder is asked about its own columns instead, since it has a
/// countable number of them and each one is real ground.
const GLOBE_LAP_BANDS: usize = 36;

/// The latitude past which going round proves nothing, in radians: the Arctic
/// Circle. See [`Game::update_world_lap`].
const POLAR_LAP_LIMIT: f64 = 66.5 * std::f64::consts::PI / 180.0;

pub fn default_difficulty() -> String {
    "prince".to_string()
}

/// What a save without a `diplomatic_favor` field reads as, so the loader can
/// tell it apart from a balance of zero.
fn favor_absent_from_save() -> f64 {
    f64::NAN
}

/// ★★★ THE BARBARIANS PLAY AT THEIR OWN DIFFICULTY — EMPEROR, NOT THE SEAT'S.
///
/// Operator directive 2026-08-24: *"We need to make the barbarians in civvis
/// more aggressive. Should still roughly match the Civ 6 behavior. But weak
/// barbarians in civvis leads us to weak training and favoring the slightly
/// wrong genes … we are playing on level 5 and higher in Civ 6 verification
/// games. Let's make the barbarians level 6 barbarians in civvis for now."*
///
/// The sixth named rung on the ladder is Emperor. Emperor is the last rung in
/// the game's standard `BarbarianAttackForces` band: it assembles two melee
/// and one ranged unit at a `SpawnRate` of 2, while Immortal and Deity switch
/// to the high band. Until now the barbarian seat read its band from the
/// *seat's* difficulty, and every native screen ran at the Prince default, so
/// the setting was not stable for public games. This key is what the
/// barbarian seat plays by, whatever the majors' rung is; the seat difficulty
/// still governs the human's camp Gold and the AI handicaps.
pub fn default_barbarian_difficulty() -> String {
    "emperor".to_string()
}

pub fn default_speed() -> String {
    "standard".to_string()
}

/// The standard turn from which `GameOptions::ai_late_science_pct` applies:
/// turn 100 at Online speed.
pub const AI_LATE_SCIENCE_FROM_STANDARD: u32 = 150;

/// Everything a setup screen gets to choose about a game.
#[derive(Clone, Debug)]
pub struct GameOptions {
    pub players: usize,
    pub width: i32,
    pub height: i32,
    pub seed: u64,
    pub max_turns: u32,
    pub city_states: usize,
    pub barbarians: bool,
    /// Which published game's rules this world is played by. Civilization VI
    /// is the only one modeled, and the only one this can be.
    pub base_ruleset: BaseRuleset,
    /// How far into history the game opens, as the era of
    /// [`crate::rules::ERA_NAMES`] every civilization starts in: zero is the
    /// stock Ancient start, and anything above it is Civilization VI's
    /// Advanced Start — the earlier eras are already researched. The rungs of
    /// the ladder this is chosen from live in [`crate::setup::START_ERAS`].
    pub start_era: usize,
    /// Which rules the far end of the game is played by. The classic era is
    /// Gathering Storm's own and the default; the modified one puts ore on the
    /// Moon and a mass driver over it. See [`crate::setup::FUTURE_ERAS`].
    pub future_era: FutureEra,
    pub map_script: MapScript,
    /// What shape the world is, asked separately from what fills it: every
    /// world type can be laid out flat or closed into a globe.
    pub map_topology: MapTopology,
    /// Whether the world has cold ends. With poles, latitude runs the climate
    /// and the extremes end in tundra, snow and sea ice; without them the
    /// world is warm from edge to edge.
    pub map_poles: MapPoles,
    pub difficulty: String,
    /// The difficulty the BARBARIAN seat plays by — its raid band and spawn
    /// cadence — independent of `difficulty`. See
    /// [`default_barbarian_difficulty`].
    pub barbarian_difficulty: String,
    pub speed: String,
    pub human_seats: BTreeSet<usize>,
    /// ⭐ MAJOR SEATS THAT PLAY THE RUNG WITHOUT ITS HANDICAP (2026-09-08):
    /// no AI yields, Combat Strength, XP, bonus start units or era boosts,
    /// and none of the below-Prince human bonuses either. The gene screen's
    /// `--handicap rivals` puts every measured seat here so only the rival
    /// chairs play with Emperor's bonuses — the shape the live Civ 6 seat
    /// meets, where WE get nothing and every rival AI gets the rung. A
    /// separate set rather than `human_seats` because a human seat is
    /// also a person's chair everywhere else (`server.rs` hands it to the
    /// browser, `odds.rs` prices it as a human, below Prince it is PAID).
    /// Empty in every save written before this field existed.
    pub handicap_exempt: BTreeSet<usize>,
    /// ⭐ A SEAT'S OWN PLACE ON THE SCALE OF CHEATING (operator, 2026-12-08:
    /// "make sure we can model firaxis ai cheating in civvis. we should be
    /// able to add this capability to any of the ais"). A major seat named
    /// here plays with exactly the bonuses Civilization VI hands its own AI
    /// that many steps over Prince, whatever the game's rung hands the other
    /// seats and whoever plays the seat (an agent of ours, the stock stand-in,
    /// a person's chair): 0 is nothing, 4 is Deity's, 5 and 6 are the Lv 9
    /// and Lv 10 steps past it (`Rules::cheat_rung`). It is the whole of the
    /// seat's handicap: the yields, Combat Strength, experience, bonus start
    /// units and era boosts all read it, and `handicap_exempt`, `human_seats`
    /// and `ai_yield_rung` no longer speak for that seat. A seat absent from
    /// the map plays the game's rung as before, so an empty map (the default,
    /// and every save written before this field) changes nothing. Must be set
    /// here rather than on the built world, like `handicap_exempt`: the bonus
    /// start units are placed during setup. See `Game::ai_handicap_spec`.
    pub seat_cheat_levels: BTreeMap<usize, usize>,
    /// ⭐ The rung whose YIELD bonus (`ai_yield_pct`) every handicapped AI
    /// seat plays, in place of `difficulty`'s own. `None` — the default — is
    /// the game's rung. Only the percentage moves: the bonus start units, the
    /// era boosts, combat strength and experience stay on the game's rung, and
    /// so does everything else it decides (city-state walls, the AI behaviour
    /// that reads the rung). See `Game::handicap_yield_spec`.
    pub ai_yield_rung: Option<String>,
    /// ⭐ The percentage every handicapped AI seat pays for the four space
    /// projects (Earth Satellite, Moon Landing, Mars Colony, Exoplanet
    /// Expedition) and, since 2026-12-23, the laser stations, over their
    /// ordinary cost. `None` — the default, and every
    /// live game — is 100. A calibration knob for `gene_screen
    /// --rival-victory-pace`: the native rival converts its science into a
    /// launch faster than the live Firaxis AI does. See
    /// `Game::space_project_cost_scale`.
    pub ai_space_project_cost_pct: Option<u32>,
    /// ⭐ The percentage of their ordinary Science every handicapped AI seat
    /// keeps from [`AI_LATE_SCIENCE_FROM_STANDARD`] standard turns on, applied
    /// to the rung's yield bonus. `None` — the default, and every live game —
    /// is 100. A calibration knob for `gene_screen --rival-late-science`: the
    /// native rival out-researches the live Firaxis AI from about turn 100.
    pub ai_late_science_pct: Option<u32>,
    /// ⭐ The handicapped AI majors make the Production, Science and Culture a
    /// citizen that Civilization VI's own AI makes at this level and turn,
    /// whatever genome they play. `None` — the default, and every live game —
    /// leaves them the rung's percentage. `Some(Default::default())` turns it
    /// on; the engine then moves the factors once a turn. A calibration knob
    /// for `gene_screen --rival-live-yields`; see `rival_yield_curve`.
    pub ai_yield_curve: Option<RivalYieldCurve>,
    /// ⭐ The techs a handicapped AI major must know before it may start one
    /// of the four space projects. `None` — the default, and every live game —
    /// is no floor. A calibration knob for `gene_screen --rival-space-floor`:
    /// the native rival beelines the space branch and launches its first
    /// satellite knowing ~50 techs, the live Firaxis AI knowing ~59.
    pub ai_space_tech_floor: Option<u32>,
    /// ⭐ How a [`Self::handicap_exempt`] seat gets a luxury from a handicapped
    /// AI major: it asks only while one of its cities is short of Amenities,
    /// this percentage of its trade turns finds the rival willing, and no
    /// rival offers one unasked. `None` — the default, and every live game —
    /// leaves the market open. A calibration knob for `gene_screen
    /// --rival-luxury-sales`; see `rival_luxury_sales`.
    pub ai_luxury_sale_pct: Option<u32>,
    /// ⭐ Every handicapped AI major leaves the Statue of Liberty alone: it is
    /// never a site the seat may build on ([`Game::wonder_left_to_others`]).
    /// `false` — the default, and every live game — changes nothing. A
    /// calibration knob for `gene_screen --rivals firaxis-faithful`: in the
    /// live Deity games that offered our seat the Statue a rival completed it
    /// once in 41, while the native chairs, which play our own genome, start
    /// it, sink Builder charges and Great Engineers into it, and are then
    /// turned away from it by `AdvancedAi::rival_leaves_the_statue` (200 to
    /// 2,700 Production left in it per chair per game, 2026-12-17).
    ///
    /// The same seats answer Aid Requests as the live field does: most they
    /// leave alone, and none gets their Gold at the finish line
    /// (`Game::leaves_the_aid_request`, [`Game::sends_no_aid_gift`]).
    pub ai_leaves_the_statue: bool,
    /// ⭐ The turn from which those seats may build the Statue of Liberty
    /// after all, as live RHAI v5 does (`gene_screen --rival-statue`). Their
    /// answers to Aid Requests stay as they are. `None` — the default, and
    /// every live game — is never.
    pub ai_statue_opens: Option<u32>,
    /// ⭐ Those seats contest a leader of the Diplomatic race, as the live CIVVIS
    /// opponents do since 2026-12-23 (`gene_screen --rival-contests-diplomacy`):
    /// [`Game::contests_the_leader`]. `false`, the default and every live game,
    /// changes nothing.
    pub ai_contests_diplomacy: bool,
    /// ⭐ The chances, in percent, those seats take to attack a religious unit of
    /// the seat under test: against one with 70 or more hit points, then against
    /// a hurt one (`gene_screen --rival-apostle-attacks`,
    /// [`Game::rival_apostle_passes`]). `None`, the default and every live game,
    /// is every chance.
    pub ai_theological_attack_pct: Option<(u8, u8)>,
    /// Optional pre-game team assignment for each major seat. An empty vector
    /// means free-for-all; otherwise it must contain exactly `players`
    /// entries. Equal non-`None` values place those seats on one team.
    pub teams: Vec<Option<usize>>,
    /// Gathering Storm's disaster intensity, 0 (none) to 4 (hyperreal).
    pub disaster_intensity: u8,
    /// New Frontier game modes to switch on. Empty — the stock Gathering
    /// Storm ruleset every tournament lobby plays — is the default.
    pub game_modes: BTreeSet<String>,
    /// Civilizations for the leading major seats, in seat order. A setup
    /// screen picks the person's own civilization here; every seat it does
    /// not name is filled from [`Self::leader_pool`], skipping anything
    /// already chosen so no two majors share an identity by accident. Empty
    /// uses that pool's stock order.
    pub civs: Vec<String>,
    /// Roster from which every unnamed seat is filled. Civilization VI leaders
    /// are the default and the only tier with modeled leader/civilization
    /// abilities or unique units; expanded historical and future Today entries
    /// are neutral identities.
    pub leader_pool: LeaderPool,
    /// Shuffle every civilization seat the lobby did not name. Kept opt-in so
    /// simulations and old saves retain their seed-for-seed stock seating;
    /// the live server enables it for newly created games.
    pub randomize_civs: bool,
    /// Whether the seats of one game turn act one after another or plan
    /// against a shared snapshot and commit together. Sequential is the stock
    /// regime and the default everywhere; see [`crate::setup::TurnStructure`]
    /// and [`crate::simultaneous`] for what the alternative changes.
    pub turn_structure: TurnStructure,
    /// The Mercy Rule: end the game the moment one seat's live win odds —
    /// the same calibrated share the spectator ribbon shows, on flat priors —
    /// reach this threshold. `None` plays every game to its natural end.
    /// The setup ladder and the measured winner-agreement behind it live in
    /// docs/ADJUDICATION.md.
    pub mercy_rule: Option<f64>,
    /// Require this many distinct victory types before a winner is declared.
    /// 1 is the stock game. Above it, each achieved victory type banks a
    /// milestone and play continues; the first civilization holding the
    /// required number of different types wins, and the turn limit falls back
    /// to whoever banked the most. Clamped to the number of enabled victory
    /// conditions.
    pub required_victory_types: usize,
    /// Which victory conditions this world plays with, the lobby's own set of
    /// checkboxes.
    ///
    /// ⚠⚠ THIS FIELD DID NOT EXIST AND `Game::new_with` HARDCODED THE DEFAULT,
    /// so `--victories` reached exactly one command. `main.rs` parses and
    /// validates the flag — a bad name is `exit(2)` — and then only the `play`
    /// server's setup carried it through; `simulate`, `soak`, `odds-audit`,
    /// `benchmark`, `rollouts` and `selfplay` all played with all six on
    /// whatever was asked for. A run refused for a typo and then silently given
    /// the wrong game is the expensive shape of that mistake.
    pub victory_conditions: VictoryConditions,
    /// What a Tactics arena grants its two sides. Ignored on a world, which
    /// earns its yields rather than being handed them.
    pub tactics: TacticsRules,
}

impl GameOptions {
    /// ⭐ `--cheat-levels`, the one spelling every surface reads a table's
    /// cheat levels in (`GameOptions::seat_cheat_levels`). One number deals
    /// that level to every major seat no person holds (`human_seats`): `5` is
    /// a table of Lv 9 AIs. A comma list deals seat by seat, one entry per
    /// major seat in seat order, and `-` (or an empty entry) leaves a seat on
    /// the game's rung: `0,5,-,6` plays seat 0 with nothing, seat 1 as a Lv 9
    /// AI, seat 2 on the game's rung and seat 3 as a Lv 10 AI. Empty text is
    /// no cheat levels. `top` is the top of the scale
    /// (`Rules::top_cheat_level`).
    pub fn seat_cheat_levels_from_text(
        text: &str,
        players: usize,
        human_seats: &BTreeSet<usize>,
        top: usize,
    ) -> Result<BTreeMap<usize, usize>, String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(BTreeMap::new());
        }
        let level = |entry: &str| -> Result<Option<usize>, String> {
            let entry = entry.trim();
            if entry.is_empty() || entry == "-" {
                return Ok(None);
            }
            match entry.parse::<usize>() {
                Ok(level) if level <= top => Ok(Some(level)),
                _ => Err(format!(
                    "cheat level {entry:?} is not on the scale of cheating: use 0 (Prince, \
                     nothing) to {top}, or - for the game's own rung"
                )),
            }
        };
        let entries: Vec<&str> = text.split(',').collect();
        if let [one] = entries.as_slice() {
            let Some(level) = level(one)? else {
                return Ok(BTreeMap::new());
            };
            return Ok((0..players)
                .filter(|seat| !human_seats.contains(seat))
                .map(|seat| (seat, level))
                .collect());
        }
        if entries.len() != players {
            return Err(format!(
                "cheat levels need one level for every AI seat or exactly {players} entries \
                 (one per major seat, - for the game's own rung), got {}",
                entries.len()
            ));
        }
        let mut levels = BTreeMap::new();
        for (seat, entry) in entries.into_iter().enumerate() {
            if let Some(level) = level(entry)? {
                levels.insert(seat, level);
            }
        }
        Ok(levels)
    }

    pub fn new(
        players: usize,
        width: i32,
        height: i32,
        seed: u64,
        max_turns: u32,
        city_states: usize,
    ) -> GameOptions {
        GameOptions {
            players,
            width,
            height,
            seed,
            max_turns,
            city_states,
            barbarians: true,
            base_ruleset: BaseRuleset::default(),
            start_era: 0,
            future_era: FutureEra::default(),
            map_script: MapScript::Pangaea,
            map_topology: MapTopology::default(),
            map_poles: MapPoles::default(),
            difficulty: default_difficulty(),
            barbarian_difficulty: default_barbarian_difficulty(),
            speed: default_speed(),
            human_seats: BTreeSet::new(),
            handicap_exempt: BTreeSet::new(),
            seat_cheat_levels: BTreeMap::new(),
            ai_yield_rung: None,
            ai_space_project_cost_pct: None,
            ai_late_science_pct: None,
            ai_yield_curve: None,
            ai_space_tech_floor: None,
            ai_luxury_sale_pct: None,
            ai_leaves_the_statue: false,
            ai_statue_opens: None,
            ai_contests_diplomacy: false,
            ai_theological_attack_pct: None,
            teams: Vec::new(),
            disaster_intensity: DEFAULT_DISASTER_INTENSITY,
            game_modes: BTreeSet::new(),
            civs: Vec::new(),
            leader_pool: LeaderPool::default(),
            randomize_civs: false,
            turn_structure: TurnStructure::default(),
            mercy_rule: None,
            required_victory_types: 1,
            victory_conditions: VictoryConditions::default(),
            tactics: TacticsRules::default(),
        }
    }
}

/// Seat the majors: the civilizations a setup screen named, in seat order,
/// then the stock roster for everything it left open.
///
/// The seats nobody asked for never collide — with each other or with a
/// chosen name — because two majors sharing a civilization by accident share
/// its unique unit, ability, agenda and city names, which reads as a bug. A
/// lobby that deliberately names the same civilization twice gets it twice:
/// a mirror match is a legitimate thing to set up, and the request is
/// unambiguous in a way an automatic fill never is. Past the end of the
/// selected roster — more majors than there are available leaders — the stock
/// fill starts again at the top.
///
/// A name outside the selected roster is ignored rather than fatal: a stale
/// client or a save naming a retired historical figure gets a valid leader in
/// the current pool instead of taking setup down.
pub fn seat_civs(
    num_players: usize,
    chosen: &[String],
    known: &BTreeSet<Name>,
    leader_pool: LeaderPool,
) -> Vec<String> {
    let leader_pool = leader_pool.available_or_default();
    let roster: Vec<&str> = leader_pool
        .entries()
        .map(|entry| entry.civ.as_str())
        .collect();
    let mut seats: Vec<Option<String>> = vec![None; num_players];
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for (seat, civ) in chosen.iter().enumerate().take(num_players) {
        if known.contains(&Name::new(civ)) && roster.contains(&civ.as_str()) {
            taken.insert(civ.clone());
            seats[seat] = Some(civ.clone());
        }
    }
    let stock: Vec<&str> = roster
        .into_iter()
        .filter(|civ| !taken.contains(*civ))
        .collect();
    assert!(
        !stock.is_empty(),
        "selected leader pool has no known leaders"
    );
    let mut stock = stock.into_iter().cycle();
    seats
        .into_iter()
        .map(|seat| seat.unwrap_or_else(|| stock.next().unwrap().to_string()))
        .collect()
}

/// Seat explicitly chosen civilizations in place, then uniformly shuffle the
/// known stock roster for every open seat. The independent roster RNG keeps
/// map generation stable when random seating is enabled.
pub fn seat_civs_randomized(
    num_players: usize,
    chosen: &[String],
    known: &BTreeSet<Name>,
    leader_pool: LeaderPool,
    rng: &mut Rng,
) -> Vec<String> {
    let leader_pool = leader_pool.available_or_default();
    let roster: Vec<&str> = leader_pool
        .entries()
        .map(|entry| entry.civ.as_str())
        .collect();
    let mut seats: Vec<Option<String>> = vec![None; num_players];
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for (seat, civ) in chosen.iter().enumerate().take(num_players) {
        if known.contains(&Name::new(civ)) && roster.contains(&civ.as_str()) {
            taken.insert(civ.clone());
            seats[seat] = Some(civ.clone());
        }
    }
    let mut stock: Vec<String> = roster
        .into_iter()
        .filter(|civ| known.contains(&Name::new(civ)) && !taken.contains(*civ))
        .map(str::to_string)
        .collect();
    for i in (1..stock.len()).rev() {
        stock.swap(i, rng.below(i + 1));
    }
    // `available_or_default` ensures a usable data pool; this assertion makes
    // a malformed rules/roster integration fail at its source rather than
    // silently inventing a civilization identity.
    assert!(
        !stock.is_empty(),
        "selected leader pool has no known leaders"
    );
    let mut stock = stock.into_iter().cycle();
    seats
        .into_iter()
        .map(|civ| civ.unwrap_or_else(|| stock.next().unwrap()))
        .collect()
}

/// Which families of legal action to enumerate.
///
/// Action families are additive. `CORE` is explicit rather than implicit, so
/// a caller looking only for unit orders or purchases does not also enumerate
/// every upgrade, spy mission, research choice and city strike. Products,
/// corporations and formations are individually small in a new game but
/// scale with every city or pair of units, so repeatedly treating them as
/// free made otherwise narrowed AI queries quadratic in a developed empire.
///
/// `Buy` and `BuyBuilding` are produced by both `PURCHASES` and `EMPIRE` —
/// the latter sells Naturalists, Rock Bands and Great Person patronage — so
/// an agent shopping with a treasury wants both. `BuyPlot` is a city purchase
/// and lives in `PURCHASES` alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ActionFamilies(u16);

impl ActionFamilies {
    /// Unit upgrades, spy missions, fortifying, levies, research and civic
    /// choices, and city strikes.
    pub const CORE: ActionFamilies = ActionFamilies(1);
    /// Everything a unit can be ordered to do: movement, attacks, promotions,
    /// improvements, religious missions, air operations, settling.
    pub const UNITS: ActionFamilies = ActionFamilies(2);
    /// `Produce`, `Buy`, `BuyBuilding`, `BuyDistrict` and `BuyPlot` in each city.
    pub const PURCHASES: ActionFamilies = ActionFamilies(4);
    /// Governments, policies, governors, religion, great people, envoys,
    /// trade routes and WMD strikes — the major-only management block.
    pub const EMPIRE: ActionFamilies = ActionFamilies(8);
    /// Incoming deals, quick offers to make, dedications and congress ballots.
    /// Valuing offers is the single most expensive block of the enumeration.
    pub const DEALS: ActionFamilies = ActionFamilies(16);
    /// Founding an industry-backed corporation on an owned tile.
    pub const CORPORATIONS: ActionFamilies = ActionFamilies(32);
    /// Moving products between slots in the empire's cities.
    pub const PRODUCTS: ActionFamilies = ActionFamilies(64);
    /// Combining Corps/Armies and forming or releasing support or naval escorts.
    pub const FORMATIONS: ActionFamilies = ActionFamilies(128);
    /// Wars, peace treaties, denunciations, missions, demands, promises and
    /// proposed diplomatic agreements against every known rival.
    pub const DIPLOMACY: ActionFamilies = ActionFamilies(256);
    /// The historical "cheap" query: preserve its old core-plus-diplomacy
    /// result while omitting unit orders, purchases and empire management.
    pub const CHEAP: ActionFamilies = ActionFamilies(497);
    pub const ALL: ActionFamilies = ActionFamilies(511);
    /// The empire game: everything a Tactics arena switches off. A
    /// battlefield seats no government, religion, Great People, envoys,
    /// trade or corporations, holds no Congress, and has nothing to
    /// negotiate — its two sides are at war from the first turn and stay
    /// there — so `legal_actions` never enumerates these on an arena and
    /// [`Game::apply`] refuses them there. See [`Action::off_the_battlefield`].
    pub const OFF_THE_BATTLEFIELD: ActionFamilies = ActionFamilies(8 | 16 | 32 | 64 | 256);

    pub fn has(self, family: ActionFamilies) -> bool {
        self.0 & family.0 == family.0
    }

    pub fn without(self, family: ActionFamilies) -> ActionFamilies {
        ActionFamilies(self.0 & !family.0)
    }
}

impl std::ops::BitOr for ActionFamilies {
    type Output = ActionFamilies;

    fn bitor(self, other: ActionFamilies) -> ActionFamilies {
        ActionFamilies(self.0 | other.0)
    }
}

/// What should end a world after somebody chooses "one more turn".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayOnMode {
    /// Keep playing until somebody earns a result other than the exact result
    /// that just stopped the game.
    #[default]
    UntilNextVictory,
    /// Keep the world live no matter which later victory requirements are met.
    Indefinite,
    /// Every civilization left plays on until only one remains. Nothing else
    /// can end the world: every other result is refused and no two
    /// civilizations can be at peace, so the survivor is the only verdict.
    LastCivStanding,
}

impl PlayOnMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "until_next_victory" => Some(Self::UntilNextVictory),
            "indefinite" => Some(Self::Indefinite),
            "last_civ_standing" => Some(Self::LastCivStanding),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::UntilNextVictory => "until_next_victory",
            Self::Indefinite => "indefinite",
            Self::LastCivStanding => "last_civ_standing",
        }
    }
}

/// The result a game most recently played on past. Keeping its exact winner
/// and path prevents a persistent victory condition from immediately stopping
/// the resumed world on the same verdict.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decided {
    pub winner: usize,
    pub victory_type: String,
    /// The lanes a Mercy Rule verdict named, carried off the live game so the
    /// extension can still say what the result it is playing past was decided
    /// on. Empty for every other victory type, and in saves written before the
    /// notation existed.
    #[serde(default)]
    pub mercy_lanes: Vec<String>,
    /// The turn the victory was declared on, not the turn play resumed.
    pub turn: u32,
    /// What ends this continuation: the next distinct result, nothing, or
    /// the last civilization left standing.
    #[serde(default)]
    pub mode: PlayOnMode,
}

impl Decided {
    /// How this past result is written down and shown. See
    /// [`Game::victory_label`].
    pub fn victory_label(&self) -> String {
        if self.victory_type == MERCY_VICTORY {
            mercy_label(&self.mercy_lanes)
        } else {
            self.victory_type.clone()
        }
    }
}

/// The victory type a Mercy Rule ending is recorded under. It answers to the
/// setup option rather than the victory checkboxes, so it is not one of
/// [`VictoryConditions::NAMES`].
pub const MERCY_VICTORY: &str = "mercy";
/// Terminal result recorded when a Tactics deadline expires with both sides
/// still alive. It is a result label, not a victory lane: `winner` remains
/// `None`, and match consumers record a draw.
pub const DRAW_RESULT: &str = "draw";
/// The victory type a capture-the-flag battle is recorded under. Like the
/// Mercy Rule it answers to its own setup option rather than the victory
/// checkboxes, so it is not one of [`VictoryConditions::NAMES`]: the flag is
/// an arena objective, and only a battle set up around one can end this way.
pub const FLAG_VICTORY: &str = "flag";
/// The result of a world played on until one civilization was left. It is not
/// one of [`VictoryConditions::NAMES`] either: no lobby checkbox asks for it,
/// and only "one more turn" can lead here.
pub const LAST_CIV_VICTORY: &str = "last_civ_standing";

/// The notation a Mercy Rule verdict is written and displayed under.
///
/// The rule stops a game the victory conditions were still deciding, so the
/// bare word "mercy" says only that it ended early — never what it ended on.
/// The notation names the lane the winner led when the odds crossed:
/// `Mercy Rule - Science`, and both lanes joined when a seat led two at once.
/// A seat that crossed on standing alone, with no progress in any open lane,
/// keeps the bare rule.
///
/// The joiner is deliberately not a comma. This exact string was written into
/// the `victory` column of the retired league's `matches.csv`, whose readers
/// split rows on commas; the recorded histories still parse only while no
/// comma ever appears here.
pub fn mercy_label(lanes: &[String]) -> String {
    if lanes.is_empty() {
        return "Mercy Rule".to_string();
    }
    let named: Vec<String> = lanes.iter().map(|lane| pretty(lane)).collect();
    format!("Mercy Rule - {}", named.join(" + "))
}

/// Victory paths that can end the game. All paths are enabled by default so
/// existing callers and saves retain the traditional rules unless a new-game
/// setup explicitly disables one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VictoryConditions {
    pub science: bool,
    pub culture: bool,
    pub religious: bool,
    pub diplomatic: bool,
    pub domination: bool,
    pub score: bool,
}

impl VictoryConditions {
    /// The lobby's victory checkboxes, in the order the setup screen lists them.
    pub const NAMES: [&'static str; 6] = [
        "science",
        "culture",
        "religious",
        "diplomatic",
        "domination",
        "score",
    ];

    /// Read a comma-separated list of the paths a lobby leaves enabled. An
    /// unrecognised name is refused rather than quietly switching off the path
    /// it was meant to keep: a misspelt setting that disables every victory
    /// produces a game nobody can win, which is indistinguishable from a
    /// correctly configured one until the turn limit.
    pub fn parse(list: &str) -> Result<VictoryConditions, String> {
        let mut conditions = VictoryConditions {
            science: false,
            culture: false,
            religious: false,
            diplomatic: false,
            domination: false,
            score: false,
        };
        let mut named = 0;
        for name in list.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            match name {
                "science" => conditions.science = true,
                "culture" => conditions.culture = true,
                "religious" => conditions.religious = true,
                "diplomatic" => conditions.diplomatic = true,
                "domination" => conditions.domination = true,
                "score" => conditions.score = true,
                other => return Err(format!("unknown victory {other:?}")),
            }
            named += 1;
        }
        if named == 0 {
            return Err("no victory named".to_string());
        }
        Ok(conditions)
    }

    pub fn is_enabled(self, victory_type: &str) -> bool {
        match victory_type {
            "science" => self.science,
            "culture" => self.culture,
            "religious" => self.religious,
            "diplomatic" => self.diplomatic,
            "domination" => self.domination,
            "score" => self.score,
            _ => false,
        }
    }
}

impl Default for VictoryConditions {
    fn default() -> Self {
        Self {
            science: true,
            culture: true,
            religious: true,
            diplomatic: true,
            domination: true,
            score: true,
        }
    }
}

/// The scaffolding roles a simultaneous planning world can play. Not part of
/// the game state: never serialized, never set on a committed game.
///
/// - `Off`: an ordinary, authoritative world. Every rule runs in full.
/// - `Rolling`: the prepare walk's rolling world. Seats take empty turns so
///   each later seat plans with upkeep applied; when the walk wraps out of
///   the cycle the world is discarded, so the wrap's world systems and the
///   next turn's upkeep are skipped — provably unread state.
/// - `Seat`: one seat's private planning copy. The world is discarded the
///   moment its plan is harvested, and the harvest reads only actions logged
///   *before* the closing `EndTurn`, so that close does the minimum needed
///   to move the turn cursor and nothing else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlanningRole {
    #[default]
    Off,
    Rolling,
    Seat,
}

/// One host combat simulation, as the mod's `preview` event reports it:
/// `CombatManager.SimulateAttackInto`'s `COMBAT_STRENGTH` and `DAMAGE_TO` for
/// both sides, and the defender's `DEFENSE_DAMAGE_TO` (wall damage).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HostStrikePreview {
    pub attacker_strength: f64,
    pub defender_strength: f64,
    pub damage_to_attacker: i32,
    pub damage_to_defender: i32,
    pub defender_wall_damage: i32,
}

/// A native menu is valid only until the unit consumes a promotion.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HostBandPromotions {
    pub held: BTreeSet<Name>,
    pub offered: BTreeSet<Name>,
}

/// The host game's side of a mirrored match: what Civilization VI reported
/// (observed yields, prices, permissions, menus) and the switches that make
/// the engine defer to it. `docs/CORE_STATE.md` measured the line: in
/// self-play every field here is empty, and blanking all of them changes
/// nothing the rules compute. `Game` holds it behind one `Arc` and reads
/// through `Deref`, so a fork of the world pays one pointer for all of it.
#[derive(Clone, Default)]
pub struct HostMirror {
    /// Military scores reported by an authoritative host, keyed by CIVVIS seat.
    ///
    /// Ordinary games leave this empty and derive strength from their units. A
    /// live mirror cannot do that for a met rival whose army is currently under
    /// fog, even though Civilization VI exposes that rival's aggregate military
    /// score to the player. Keeping the host score here lets the ordinary AI use
    /// the public information without inventing hidden unit positions.
    pub observed_military_power: Arc<BTreeMap<usize, f64>>,
    /// Per-unit facts an authoritative host exported about units in a live
    /// mirror — the upgrade verdict and bill, the per-type upkeep, the movement
    /// allowance, a Spy's operation and menu. Own units and visible foreign
    /// units may carry different subsets. See [`HostUnitFacts`] for which
    /// decision reads each. Empty in native games.
    pub host_unit_facts: Arc<BTreeMap<u32, HostUnitFacts>>,
    /// Foreign postings covered by a mirrored seat's confirmed native Spy
    /// departure. A traveling Spy is off the host unit list until arrival.
    /// These are reservations, not units or legal mission offers.
    pub host_inbound_spy_posts: Arc<BTreeSet<u32>>,
    /// The host treasury's bill by source for mirrored seats, read by
    /// [`Game::unit_gold_maintenance`] and
    /// [`Game::infrastructure_gold_maintenance`] in place of the board's own
    /// sums. Empty in native games.
    pub host_maintenance: Arc<BTreeMap<usize, HostMaintenance>>,
    /// Public host score for mirrored seats. Empty in native CIVVIS games.
    pub observed_score: Arc<BTreeMap<usize, i64>>,
    /// Wars between two met rivals as the live host reports them (each
    /// rival's `at_war_with`), as `(low, high)` seat pairs. Kept apart from
    /// `at_war`, which every war reader of the planner consults, so the host
    /// fact reaches only the readers that ask for it
    /// ([`Game::rivals_at_war`]). Empty in native CIVVIS games.
    pub observed_rival_wars: Arc<BTreeSet<(usize, usize)>>,
    /// Hotseat: the met rival seats a person plays, as the live host's
    /// export marks them (`rivals[].person`, written only on a hotseat
    /// install). Read only by the opt-in `person-units-threaten-civilians`.
    /// Empty in native CIVVIS games and on every single-player board.
    pub observed_person_rivals: Arc<BTreeSet<usize>>,
    /// The policy cards the live host's previews last showed each rival to
    /// hold. Empty in native CIVVIS games.
    pub observed_rival_cards: Arc<BTreeSet<(usize, PreviewedCard)>>,
    /// Hotseat: the met rival seats another CIVVIS seat of the same table
    /// plays, as the live host's export marks them (`rivals[].fellow_seat`,
    /// written only on a hotseat install from `HotseatSeats`). The table
    /// counts a win by any CIVVIS seat as ours, so the space-race threat
    /// readers pass them over ([`Game::shares_the_win`]). Empty in native
    /// CIVVIS games and on every single-player board.
    pub observed_fellow_seats: Arc<BTreeSet<usize>>,
    /// Current host Palace locations, distinct from original capitals required
    /// for Domination. Empty in simulated games and older host snapshots.
    pub observed_city_palaces: Arc<BTreeMap<u32, bool>>,
    /// Cities whose imported pressure values encode majority and conversion
    /// warnings rather than measured accumulated pressure. Spreading and
    /// religious combat cannot forecast a conversion from these markers.
    pub observed_city_religion_markers: Arc<BTreeSet<u32>>,
    /// The religion rows a live host's city banner showed for each mirrored
    /// city: followers, pressure per turn and lifetime pressure. Empty in
    /// simulated games, whose `City::pressure` is already the real figure.
    pub observed_city_faiths: Arc<BTreeMap<u32, Vec<ObservedCityFaith>>>,
    /// Host gross strategic income minus the reconstructed board's income.
    /// Corrections preserve policy and improvement counterfactuals on clones.
    /// Empty in simulated games; refreshed on each host snapshot.
    pub observed_strategic_income_adjustments: Arc<BTreeMap<usize, BTreeMap<Name, f64>>>,
    /// Exact host trade-route capacity for mirrored seats. Native games derive
    /// this from their own infrastructure and leave the map empty.
    pub observed_trade_capacity: Arc<BTreeMap<usize, i64>>,
    /// Own Spy limit reported by the live host, including leader bonuses.
    /// Only the mirrored player (seat zero) has an observation.
    pub observed_spy_capacity: Option<i64>,
    /// Exact Firaxis leader type for mirrored seats. CIVVIS models one leader
    /// per civilization, while Civ VI can seat alternates and personas; keeping
    /// the host type separate preserves identity without claiming their rules
    /// have been folded into the modeled civilization.
    pub observed_leader_types: Arc<BTreeMap<usize, String>>,
    /// The Great Generals, Great Admirals and Comandante Generals the host
    /// shows this seat, which help the units beside them. Empty in native
    /// games, where a Great Person is used the turn it is recruited.
    pub great_commanders: Arc<Vec<GreatCommander>>,
    /// Host-to-model yield corrections for mirrored empires. Native games leave
    /// this empty. A correction, rather than an absolute replacement, preserves
    /// counterfactual deltas when the AI evaluates a policy or build on a clone.
    pub observed_yield_adjustments: Arc<BTreeMap<usize, crate::rules::Yields>>,
    /// Public empire-wide figures from an authoritative host which cannot be
    /// reconstructed from fog-limited city and unit records. Native games leave
    /// this empty and derive every standing from their full board.
    pub observed_public_empire_stats: Arc<BTreeMap<usize, ObservedPublicEmpireStats>>,
    /// Seats known to own cities omitted from this partial board. Existence
    /// alone prevents speculative casualties from falsely eliminating them.
    pub unseen_city_owners: BTreeSet<usize>,
    /// The religion a majority of a seat's cities follow, as the host reports
    /// it for every met major (`GetReligionInMajorityOfCities`, the test the
    /// shipped religion tab runs to call a civilization converted), keyed by
    /// seat. [`Game::majority_religion_of`] prefers it to counting the cities
    /// the board holds, which for a rival are only the ones in view. Empty on
    /// a native game.
    pub observed_majority_religion: Arc<BTreeMap<usize, String>>,
    /// Tourists one seat's culture draws from another as the host counts them
    /// (`GetTouristsFrom` on the source's culture), keyed (tourism source,
    /// where the tourists come from) — the order `visiting_tourists_from`
    /// takes. The mirror records our seat's draw from each met rival, the
    /// per-rival term of `foreign_tourists`. Empty on a native game.
    pub observed_visiting_tourists: Arc<BTreeMap<(usize, usize), i64>>,
    /// Per-city host-to-model corrections and exact citizen assignments for a
    /// mirrored Firaxis turn. Native games leave these empty. Corrections are
    /// additive so counterfactual buildings, policies, and assignments still
    /// contribute their modeled delta instead of being hidden by an override.
    pub observed_city_yield_adjustments: Arc<BTreeMap<u32, crate::rules::Yields>>,
    /// Per-city host-to-model Amenity-surplus corrections for a mirrored
    /// Firaxis turn. Native games leave this empty. Like yield corrections,
    /// these are additive: a planned Arena, Luxury, or policy still changes
    /// the projected surplus instead of being masked by a frozen host value.
    pub observed_city_amenity_adjustments: Arc<BTreeMap<u32, i64>>,
    /// Per-city host-to-model Housing corrections for a mirrored Firaxis
    /// turn, the Amenity map's twin: `host - model`, added inside
    /// [`Game::city_housing`] so the board reads the host's ceiling while a
    /// planned Granary or Aqueduct still moves the projection by its modeled
    /// amount. Native games leave this empty.
    pub observed_city_housing_adjustments: Arc<BTreeMap<u32, f64>>,
    /// Per-plot host-to-model yield corrections for a mirrored Firaxis turn:
    /// `Plot:GetYield` minus CIVVIS's own tile model, on the plots the host
    /// reports worked. Added inside [`Game::workable_tile_yields`], so the
    /// board pays a tile what the host pays it — including the terms only the
    /// host can know, such as the fertility an eruption or a flood left on the
    /// ground (Rome on run civvis-20260816T003229Z read **+12 Food** over the
    /// model for forty turns on volcanic soil) — while a counterfactual
    /// improvement still moves the tile by its modeled amount. Native games
    /// leave this empty.
    pub observed_tile_yield_adjustments: Arc<BTreeMap<Pos, crate::rules::Yields>>,
    /// Trading Posts on the host's own path for one of our routes, keyed by
    /// (origin, destination) city and filed (own cities, foreign cities). The
    /// host's pathfinder follows roads the model's straight-line walk does
    /// not; where the mirror knows the host's answer it is the one that pays
    /// (`trading_post_route_gold`). Empty on a native game.
    pub observed_route_posts: Arc<BTreeMap<(u32, u32), (i64, i64)>>,
    /// Where the host houses this seat's Great Works, by city and kind, when
    /// the mirror has read it: the host's own placement is the one that
    /// pays, not the model's best-slot heuristic (a Relic the host kept in
    /// Rome's Palace read "+6 from GreatWorks" there while the model housed
    /// it in Mediolanum's St. Basil's, run civvis-20260816T233226Z t154+).
    /// `None` on a native game or an export without the works.
    pub observed_great_work_housing: Option<Arc<BTreeMap<u32, BTreeMap<String, usize>>>>,
    /// What the host says one of our routes pays its ORIGIN, keyed by
    /// (origin, destination) city — the Trade Overview's own sum of route,
    /// path and modifier yields under the international multiplier. Stands
    /// in for the model's route yield where present; empty on a native game.
    pub observed_route_yields: Arc<BTreeMap<(u32, u32), crate::rules::Yields>>,
    /// Host-to-model incoming-route count deltas, keyed by destination city
    /// and stored as `(foreign, domestic)`. A foreign route whose origin city
    /// is still behind fog cannot be represented in `Game::routes`; this
    /// correction preserves the host's destination-side count while keeping
    /// counterfactual route additions/removals modeled. Empty on a native game.
    pub observed_incoming_route_deltas: Arc<BTreeMap<u32, (i64, i64)>>,
    pub observed_city_worked_tiles: Arc<BTreeMap<u32, Vec<Pos>>>,
    pub observed_city_specialists: Arc<BTreeMap<u32, Vec<String>>>,
    /// Observed loyalty rates for owned cities, keyed by CIVVIS city id.
    /// Populated by the live mirror and native player decision views.
    pub observed_city_loyalty_per_turn: Arc<BTreeMap<u32, f64>>,
    /// Current local-player settler-lens nearby-city pressure. Used only for
    /// prospective settlements; an absent plot is not a zero-pressure reading.
    pub observed_settlement_loyalty: Option<Arc<NativeSettlementPressure>>,
    /// Observed banner defense strengths for reconstructed cities.
    pub observed_city_strength: Arc<BTreeMap<u32, f64>>,
    /// Visible host city ranged strength, already including native modifiers.
    pub observed_city_ranged_strength: Arc<BTreeMap<u32, f64>>,
    /// Host-reported outer-defense capacity for mirrored cities. Native games
    /// derive this from wall buildings and leave the override empty.
    pub observed_city_max_wall_hp: Arc<BTreeMap<u32, i32>>,
    /// `breach-support-reads-the-wall-tier`: read a mirrored city's wall tier
    /// from its observed wall pool when deciding whether a Battering Ram or a
    /// Siege Tower works on it. A rival city's record carries its wall bars,
    /// not its buildings, so `city_building_effect` read no immunity from
    /// Medieval or Renaissance Walls it could not see. Set by the seat each
    /// turn; native games leave the observed pool empty, so it changes nothing
    /// there.
    pub observed_wall_tier_rules: bool,
    /// `trade-quotes-pay-the-lump`: the seat whose own quick-deal quotes are
    /// paid as one rounded-up Gold lump whenever the payer's treasury covers
    /// it, instead of the floored lump plus a per-turn sliver that
    /// `quoted_payment` checks against `empire_gold_per_turn`. That proxy (4
    /// Gold a city less unit and building upkeep, floored at zero) reads zero
    /// from about turn 100 for a built-up empire whose real income is 30-200,
    /// so every fractional quote it is party to vanishes. Set by the seat each
    /// turn; `None` changes nothing.
    pub lump_quote_viewer: Option<usize>,
    /// `builders-route-around-mountains`: a Builder never enters a mountain,
    /// whatever the Ski Resort unlock. The host's move pathing put none of
    /// ours on a mountain in 984 Builder-turns after Professional Sports over
    /// two 10-13 games and refused every move that ended on one, while the
    /// board routed Builders across them. Set by the seat each turn.
    pub observed_builders_avoid_mountains: bool,
    /// The seats whose World Congress ballots the live host moves onto the
    /// side the other cast votes carry before the session resolves
    /// (`CivvisWcJoinCast` / `DvJoinCast` in `CivvisControlAgent.lua`, armed
    /// live since 2026-12-05). Live, the rivals vote before our seat and the
    /// host reads their selections off `GetReview`; a native game resolves
    /// the session itself, so the self-play harness names the seats our
    /// strategies play and [`Game::join_the_cast`] does the same move at
    /// resolution. Empty everywhere else: nothing changes. Not carried in a
    /// save.
    pub congress_host_joiners: BTreeSet<usize>,
    /// Sites a HOST ruleset forbids for a reason CIVVIS's own rules cannot see.
    ///
    /// ★★★★ Empty in an ordinary game, and load-bearing when CIVVIS is driving a
    /// foreign engine. Civilization VI refused 141 `FOUND_CITY` orders in one run and
    /// 18 in another while the site picker re-chose the SAME tile at turns 20, 33 and
    /// 79 — because nothing carried the refusal back, so every turn re-derived the
    /// same answer from the same board and re-sent the same rejected order. Peak city
    /// count was 2 in every run of the ladder.
    ///
    /// The fix is the one this whole bridge keeps needing: stop lying to CIVVIS. A
    /// site the host rejected is recorded here, `can_found_city` honours it, and the
    /// planner routes around it on its own. Filtering the order at the bridge instead
    /// would only have made the turn do nothing — CIVVIS would never learn to pick
    /// somewhere else.
    pub blocked_city_sites: Arc<BTreeSet<Pos>>,
    /// Tiles a HOST ruleset will not let a builder improve, for the same reasons and
    /// with the same emptiness in an ordinary game as [`Game::blocked_city_sites`].
    ///
    /// ★★★★ The largest refusal category measured: **311 `IMPROVEMENT_MINE`
    /// refusals in one run**, 51 and 31 in others. CIVVIS names improvements from ITS
    /// terrain model and the two rulesets do not agree tile for tile, so a tile it
    /// believes is a mine site simply stays bare — and because the mirror then keeps
    /// reporting an undeveloped empire, CIVVIS orders another builder. One run ended
    /// with seven builders alive against an army of one.
    pub blocked_improvement_sites: Arc<BTreeSet<Pos>>,
    /// Improvements a HOST ruleset refused on one tile, by name. A refusal that
    /// names its improvement condemns that improvement there, not the ground:
    /// only a refusal without a name lands in
    /// [`Game::blocked_improvement_sites`].
    ///
    /// ★★★ ONE REFUSED ALCÁZAR HID THE EMPIRE'S ONLY ALUMINUM. Live King
    /// 20261001T042554Z: a Builder asked for an Alcázar on the Farm at
    /// (31,29) on turn 112 and the host refused it. The tile was blocked for
    /// every improvement for the rest of the game, so when Radio revealed
    /// Aluminum under that Farm and Advanced Flight landed on turn 160, the
    /// Mine was never valid: eight Builders stood idle, the Bomber wing was
    /// stood down "no Aluminum" on turn 174, and the Mine went in on turn
    /// 203 only because a restarted bridge had lost the old refusal.
    pub blocked_improvements: Arc<BTreeMap<Pos, BTreeSet<Name>>>,
    /// ★★★★ GROUND A GREAT PERSON STANDS ON, keyed to its owner. Empty in an
    /// ordinary game; the live mirror fills it because CIVVIS does not model
    /// Great People as units and drops them from the board (see
    /// `mirror::is_great_person`), so a plot the host has occupied read as EMPTY.
    ///
    /// Civilization VI stacks one civilian per plot and a Great Person is a
    /// civilian, so a Builder or Settler cannot end a move on one — exactly as
    /// this engine treats a plot holding a friendly unit of the same class — and
    /// a foreign Great Person blocks every unit but a religious one, at war or
    /// not (Firaxis captures no Great Person; live King
    /// civvis-20261004T160213Z). Religious units hold a layer of their own. On
    /// run `civvis-20260816T003229Z` the founded, zero-charge Prophet stood on
    /// (7,25) beside the capital from turn 73 to the end; a Builder with two
    /// charges left was ordered `MOVE_TO (7,25)` on 25 consecutive turns
    /// (t175–t199) and never moved, because CIVVIS chose that tile as its
    /// improvement target and Firaxis refused the step every time. Nothing on
    /// the board could tell it otherwise.
    ///
    /// Honoured in the two places the board answers "can a unit be here":
    /// [`Game::valid_improvements`] offers nothing on such a plot (the same
    /// contract as `blocked_improvement_sites` — a tile a builder cannot reach
    /// must offer nothing, or the builder loops on it), and `can_enter_past`
    /// refuses the step for the layers Firaxis refuses it for.
    pub great_person_plots: BTreeMap<Pos, usize>,
    /// ★★★★★ PROMOTIONS THE HOST REFUSED, so CIVVIS stops asking for them again.
    ///
    /// Every other host refusal already had a block set — `blocked_city_sites`,
    /// `blocked_improvement_sites`, `blocked_trade_routes`, `blocked_policies`,
    /// `blocked_districts`, `blocked_wonders`, `blocked_production` — and
    /// promotions had NONE, so a refused promotion was re-requested every turn
    /// for the rest of the game.
    ///
    /// Measured over every run recorded on 2026-08-03: **411 `promotion_refused`
    /// events from only 19 distinct (unit, promotion) pairs — a median of 13
    /// retries each and a maximum of 71.** Only 11% were asked once. The two
    /// populations:
    ///
    /// - **318 on UNIT_APOSTLE** (Translator, Chaplain, Debater, Indulgence
    ///   Vendor, Proselytizer). A Civilization VI Apostle takes ONE promotion when
    ///   it is created and can never be promoted again, so every repeat was
    ///   guaranteed to fail from the first refusal onward.
    /// - **93 `PROMOTION_ECHELON` on UNIT_PIKE_AND_SHOT.**
    ///
    /// Keyed by unit id and promotion, because the refusal is specific to both:
    /// another unit of the same kind may legitimately take the promotion this one
    /// cannot.
    pub blocked_promotions: Arc<BTreeMap<u32, BTreeSet<Name>>>,
    /// Current native Rock Band promotion offers; absent means unobserved.
    pub host_band_promotions: Arc<BTreeMap<u32, HostBandPromotions>>,
    /// ★★★ STRIKES THE HOST REFUSED THIS TURN, so a later frame of the same
    /// turn does not propose the identical shot again.
    ///
    /// `(attacker, target)` in CIVVIS unit ids and axial tiles. A live mirror
    /// fills it per turn from the mod's `range_attack_refused` (line of sight,
    /// range, spent attacks — the host's own `why`) and `war_refused` (a strike
    /// the engine would answer with a war the agent never declared) events;
    /// native games leave it empty. Gated where `blocked_promotions` is: at
    /// the one legality each chooser and the applier itself pass through
    /// (`legal_actions_within`'s strike loops, `ranged_order_is_legal`,
    /// `melee_order_is_legal`, `do_attack`, `do_ranged`), so a pre-pass that
    /// proves a strike on a private board (`live_finishing_candidates`) is
    /// refused the same way the picker is.
    pub blocked_strikes: Arc<BTreeSet<(u32, Pos)>>,
    /// Explicit host declaration refusals, keyed by (actor, target, observed
    /// turn). They mask voluntary war actions only on that observed turn;
    /// hypothetical later turns and games without host facts use normal rules.
    pub host_war_blocks: Arc<BTreeSet<(usize, usize, u32)>>,
    /// Exact native permissions for unilateral war types, refreshed per board.
    /// Present observations require an explicit true for the selected type;
    /// missing observations and later simulated turns use ordinary rules.
    pub host_war_type_permissions: Arc<BTreeMap<(usize, usize), ObservedWarTypes>>,
    /// Native envoy permissions for (actor, city-state), with observed turn.
    /// Only that turn uses the host answer; simulations without it retain
    /// their own rules. Contact, a living minor and an available envoy remain
    /// mandatory even when the host permits placement.
    pub host_envoy_permissions: Arc<BTreeMap<(usize, usize), (u32, bool)>>,
    /// What the host answers for a levy by (actor, city-state), with the
    /// observed turn: its price, or `None` when it refuses one. Only that turn
    /// uses the answer.
    pub host_levy_quotes: Arc<BTreeMap<(usize, usize), ObservedLevyQuote>>,
    /// ★★★ THE HOST'S OWN PRICE OF A STRIKE, asked for this turn and answered
    /// without fighting it. Keyed `(attacker, target, ranged)` in CIVVIS unit
    /// ids and axial tiles; the value is Civilization VI's
    /// `CombatManager.SimulateAttackInto` result as the mod's `preview` event
    /// carries it (`CivvisLedger.preview`, answering a `preview` order). Per
    /// turn, from the run's events; native games leave it empty. Read through
    /// [`Game::host_preview`]; nothing else consumes it yet.
    pub host_previews: Arc<BTreeMap<(u32, Pos, bool), HostStrikePreview>>,
    /// Origin/destination pairs a host engine rejected for a trade route.
    /// Native games leave this empty; a live mirror learns it from Firaxis so an
    /// unreachable city is not offered again every turn on geometric range alone.
    pub blocked_trade_routes: Arc<BTreeSet<(Pos, Pos)>>,
    /// Policy cards a HOST ruleset has retired, for the same reasons and with the
    /// same emptiness in an ordinary game as [`Game::blocked_city_sites`].
    ///
    /// ★★★★ Measured on live run `civvis-20260801T012454Z`: `POLICY_ILKUM` was chosen
    /// and refused **105 times**, `DISCIPLINE` 6 and `AGOGE` 1 — **112 of 813
    /// refusals**, third behind movement and `no_params`. Civilization VI knew every
    /// time (`culture:IsPolicyObsolete`) and said so in the refusal reason; nothing
    /// carried it back, so CIVVIS re-derived the same card from the same board on
    /// almost every turn of the game.
    ///
    /// [`Game::available_policies`] already computes an obsolete set from each card's
    /// `replaces` list. That is the right mechanism and it is under-populated — 22 of
    /// 41 shipped rows carry no successor — but **filling it in is what PR #703 is
    /// blocked on**: the rows are ruleset data, so changing them moves
    /// `Rules::source_fingerprint`. That value is a pinned test, nothing more: checked
    /// 2026-11-29 (#6141), nothing in `src/`, `tools/`, `beta/`, `deploy/` or
    /// `tools/ops/` reads it or refuses a game on it, and #6138 and #6141 moved it.
    ///
    /// ⚠ This set deliberately does NOT go near that. It is per-game reconstruction
    /// state carried beside the board, exactly like the two above, so the fingerprint
    /// does not move and no rated game is invalidated. It fixes the mirrored game
    /// without pretending to fix the ruleset — and an ordinary CIVVIS game leaves it
    /// empty, so nothing about simulated play changes.
    pub blocked_policies: Arc<BTreeSet<Name>>,
    /// Current policy eligibility observed from a host, scoped to its mirrored
    /// seat. Unlike historical refusals this is replaced on each observation:
    /// government changes and Congress bans can make a card available again.
    /// An absent seat entry preserves ordinary simulation rules.
    pub host_policy_choices: BTreeMap<usize, BTreeSet<Name>>,
    /// A native policy transaction window, scoped to its observed seat and
    /// turn. Absent in ordinary games and legacy host snapshots.
    pub host_policy_windows: BTreeMap<usize, HostPolicyWindow>,
    /// Pantheon beliefs a HOST has already granted to another player, for the same
    /// reasons and with the same emptiness in an ordinary game as
    /// [`Game::blocked_city_sites`].
    ///
    /// The host's chooser reports unavailable pantheons before our opening
    /// choice. The mirror combines them with `taken_BELIEF_<X>` refusals
    /// without guessing which rival owns the belief. An ordinary CIVVIS
    /// game leaves this empty.
    pub blocked_pantheons: Arc<BTreeSet<Name>>,
    /// Districts a HOST ruleset will not place, per city, for the same reasons and
    /// with the same emptiness in an ordinary game as [`Game::blocked_city_sites`].
    ///
    /// ★★★★ Measured on live run `civvis-20260801T024428Z`: `DISTRICT_GOVERNMENT`
    /// refused **24** times by turn 115 and `build_no_plot` fired **39** times, every
    /// one of them the same district. Civilization VI offers no plot for a Government
    /// Plaza once one exists — it is one per civilization — and CIVVIS re-chose it
    /// from the same board turn after turn. Each discard leaves the city with nothing
    /// queued, so `ENDTURN_BLOCKING_PRODUCTION` fires and the hand-written ladder
    /// picks instead; on that run only 11 of 55 builds were CIVVIS's.
    ///
    /// ⚠⚠ **KEYED BY CITY, AND THAT IS THE WHOLE CARE IN THIS FIX.** The host refuses
    /// a district for two opposite reasons: it is impossible *anywhere* (Government
    /// Plaza), or *this* city has no room. A global set would stop CIVVIS building
    /// Campuses across the empire the first time one city ran out of space — trading a
    /// small waste for a large one. The mod now sends the city id with the refusal so
    /// the block can be scoped; before this it sent only a bare hash.
    pub blocked_districts: Arc<BTreeMap<u32, BTreeSet<Name>>>,
    /// Fresh district plots Firaxis explicitly approved after rejecting a different
    /// CIVVIS coordinate. Native games leave this empty. A positive host candidate
    /// wins over the accompanying temporary refusal, so the next planner decision
    /// can select a real placement instead of waiting out the cooldown.
    pub host_district_sites: Arc<BTreeMap<u32, BTreeMap<Name, BTreeSet<Pos>>>>,
    /// Fresh wonder plots Firaxis explicitly approved after rejecting a different
    /// CIVVIS coordinate. Like [`Game::host_district_sites`], this is bridge-only
    /// feedback: a positive host answer wins over its paired temporary refusal so
    /// the next decision can start the same wonder on legal ground.
    pub host_wonder_sites: Arc<BTreeMap<u32, BTreeMap<Name, BTreeSet<Pos>>>>,
    /// Wonders a HOST engine says have no legal plot IN THIS CITY, scoped for the
    /// same reason as [`Game::blocked_districts`] — Hanging Gardens needs a river
    /// and Great Bath floodplains, so one city having no ground says nothing about
    /// the next.
    ///
    /// ★★★★ The wonder half of `build_no_plot` was being DROPPED. That parser reads
    /// only the event's `district` key, and the mod emits a refused wonder under
    /// `building`, so every wonder refusal fell through it silently. Measured over
    /// 20 live runs: **370 wonder refusals against 55 district ones**, from only 29
    /// distinct (run, city, wonder) combinations — a mean of 12.8 re-asks each and
    /// **53 consecutive turns** at worst of one city ordering one wonder Firaxis had
    /// no ground for. `HANGING_GARDENS` 159, `GREAT_BATH` 129, `TEMPLE_ARTEMIS` 45.
    pub blocked_wonders: Arc<BTreeMap<u32, BTreeSet<Name>>>,
    /// World-unique wonders the live host has ruled out everywhere.
    ///
    /// `blocked_wonders` is deliberately city-local: an ordinary zero-site answer
    /// can mean this city lacks a river or floodplain. But the control bridge also
    /// records the host's number of offered locations. An explicit `offered: 0` for
    /// a model-legal wonder means Firaxis has no target anywhere, most commonly
    /// because an unseen rival already completed that world unique. Carry that
    /// stronger, permanent live-only fact separately so the next developed city
    /// does not spend a production decision rediscovering it. Native games leave
    /// the set empty.
    pub host_unavailable_wonders: Arc<BTreeSet<Name>>,
    /// Production choices a HOST ruleset has refused in a particular city.
    ///
    /// The bridge keeps these blocks on a short cooldown: a missing prerequisite or
    /// temporary host rule must be allowed to become legal later, while an item the
    /// host has just rejected must not be selected from the same reconstructed board
    /// on every turn. Keys are typed (`building:library`, `unit:warrior`, ...), so a
    /// name shared by two production tables cannot suppress the wrong kind of item.
    pub blocked_production: Arc<BTreeMap<u32, BTreeSet<String>>>,
    /// Purchases a HOST ruleset has recently refused in a particular city.
    ///
    /// This is deliberately separate from [`Game::blocked_production`]. A host may
    /// reject buying a unit while still allowing the city to build it, and merging
    /// the two would turn an actuation mismatch into the exact production starvation
    /// the feedback is meant to repair. Ordinary CIVVIS games leave this empty.
    pub blocked_purchases: Arc<BTreeMap<u32, BTreeSet<String>>>,
    /// The HOST's production menu per city, keyed like `blocked_production`
    /// (`unit:warrior`, `formation:warrior:1`, `building:library`,
    /// `wonder:pyramids`, `district:campus`, `project:...`): every item the
    /// engine's `BuildQueue:CanProduce(hash, false, true)` says this city can
    /// START now, with its cost and turns (`StateCity::buildable`). Empty in
    /// an ordinary game and on an export without the key, so neither changes.
    /// When a city has an entry, [`Game::can_produce`] refuses any unit,
    /// formation, building, wonder, district or project the menu does not
    /// list — the positive gate beside the refusal cooldown — and
    /// [`Game::item_cost_for_city`] prices from it.
    pub host_buildable: Arc<BTreeMap<u32, BTreeMap<String, HostMenuEntry>>>,
    /// Spaceport cities where completed Terrestrial Laser Stations need
    /// more Power than the host reports outside an active project.
    pub host_laser_power_shortfalls: BTreeSet<u32>,
    /// The HOST's saved work per city on PAUSED units, buildings and projects
    /// (`StateCity::buildable[].pr`, from `BuildQueue:GetUnitProgress`,
    /// `GetBuildingProgress` and `GetProjectProgress`), keyed like
    /// [`City::production_progress`] (`unit:builder`, `building:library`,
    /// `project:...`), positive readings only. Districts are bound to their
    /// foundation by the mirror instead; Wonders and formations need a plot or
    /// tier this key does not carry and are left out. Read only by the opt-in
    /// gene `saved-work-is-seen`. Empty in an ordinary game.
    pub host_saved_work: Arc<BTreeMap<u32, BTreeMap<String, f64>>>,
    /// Observed native per-technology costs and saved research progress, by
    /// player. Like production menus, these are refreshed host facts, not rules.
    pub host_research_quotes: Arc<BTreeMap<usize, BTreeMap<Name, HostResearchQuote>>>,
    /// Generated rules before the native mirror applied revealed prerequisite
    /// observations. Restored on every refresh, including older/missing exports.
    /// Saves keep that valid generated layout plus the observed differences.
    pub(crate) host_research_base_rules: Option<Arc<Rules>>,
    /// Nodes whose complete prerequisite list was revealed in this host frame.
    /// Transient observation metadata; refreshed after a native save is loaded.
    pub(crate) host_revealed_research: Arc<BTreeSet<Name>>,
    /// Instantaneous native CanResearch readings, by mirrored player and node.
    /// Hypothetical prerequisite searches continue to use the rules graph.
    pub(crate) host_research_eligibility: Arc<BTreeMap<usize, BTreeMap<Name, bool>>>,
    /// Native strategic-resource prices for units and formations in each city,
    /// from `BuildQueue:GetUnitResourceCost(index, formation)`. These already
    /// include the host's modifiers; absent prices use the ordinary rules.
    pub host_unit_resource_prices: Arc<BTreeMap<u32, BTreeMap<String, f64>>>,
    /// The HOST's purchase menu per city, same keys: what
    /// `CityManager.CanStartCommand(city, PURCHASE, ...)` says this city can
    /// BUY now and what `CityGold:GetPurchaseCost` charges
    /// (`StateCity::purchasable`). When a city has an entry the three purchase
    /// pricers answer from it and nothing else; an item off the menu is not
    /// for sale.
    pub host_purchasable: Arc<BTreeMap<u32, BTreeMap<String, HostPurchaseEntry>>>,
    /// Native plot-purchase prices and prospective Acropolis sites. A present
    /// empty city menu supplies no purchase; absent observations retain the
    /// ordinary model price. Refreshed independently of buildable districts.
    pub host_plot_purchases: Arc<BTreeMap<u32, Vec<HostPlotPurchaseEntry>>>,
    /// The plots the host's `GetOperationTargets(BUILD)` offers a district in
    /// a city, kept only when the export carried the complete offer. A site
    /// outside it is not producible and `district_sites` drops it.
    pub host_district_plots: Arc<BTreeMap<u32, BTreeMap<Name, BTreeSet<Pos>>>>,
    /// Actual native specialty-district limit, including Great Person bonuses.
    /// Missing entries retain the ordinary population-derived limit.
    pub host_district_capacity: Arc<BTreeMap<u32, usize>>,
    /// Tiles a HOST says the mirrored seat can see RIGHT NOW, over and above what
    /// this engine's own sight model derives. Empty in an ordinary CIVVIS game.
    ///
    /// ★★★★★ THE EXPORT IS THE HOST'S VISIBILITY ANSWER, AND WE WERE THROWING IT
    /// AWAY. Civilization VI exports a rival's or a minor's units *only under
    /// current visibility* — `StateMinor` says so in its own doc — and the bridge
    /// plants exactly those units on the board. Then
    /// [`Game::player_vision_now`] RE-DERIVES what the seat can see, from this
    /// engine's sight radii and height field on a reconstructed map, and the
    /// tactical layer believes the derivation instead of the export. Every place
    /// the two disagree, an enemy Civilization VI is showing us is invisible to
    /// the agent deciding whether to shoot it.
    ///
    /// ⚠⚠⚠ Measured on live run `civvis-20260803T191900Z`, the 49 turns of
    /// Kongo's war (t203-250) that cost Arpinum and Arretium and ended the game
    /// at **479 against the winner's 1214**: an enemy was in the export on **49
    /// of 49 turns**, our units stood **adjacent to one on 95 unit-turns** and
    /// within range 2 — the range of the Field Cannons and Trebuchets that were
    /// most of the army — on **197**. Attacks issued: **37**. The army declined
    /// **81%** of the shots the host was showing it.
    ///
    /// `ForcePosture` only reaches `Engage` through
    /// `g.sees(&visible, enemy.pos) && battlefront_unit_visible(..)`, so with the
    /// derivation disagreeing it fell through to `Muster` — "still gathering" —
    /// turn after turn while the cities burned. The same disagreement is what
    /// `blind_ranged_tiles_charged` counts: 3 to 13 tiles on 45 separate turns.
    ///
    /// ⚠ Deliberately a stored set rather than "foreign units imply visibility".
    /// That inference is only sound for a MIRRORED board, where every foreign unit
    /// arrived from an export gated on sight. In ordinary self-play the board holds
    /// the full simulation, and reading it the same way would hand every AI player
    /// perfect vision of the entire world.
    pub host_observed: Arc<BTreeSet<Pos>>,
    /// The host's own seats play RHAI v5, by the mod id the game reported at
    /// launch (`mirror::Seat::rival_mods`). False on every board that is not a
    /// reconstruction. Not carried in a save: the run's seat event has it.
    pub rivals_play_rhai_5: bool,
    /// Exact foreign Spaceport parents carried by the native plot export.
    /// A nearby reconstructed city is not evidence that it hosts this pad.
    /// No row for inferred or unknown parents, or for the model board.
    pub observed_foreign_spaceport_parents: Arc<BTreeMap<Pos, u32>>,
    /// Planning-board city IDs with a currently visible,
    /// explicitly parented Spaceport foundation. Unlike a finished district,
    /// the foundation offers no yields or Disrupt Rocketry.
    pub host_visible_spaceport_foundations: Arc<BTreeSet<u32>>,
    /// Appeal as the host counts it, per plot (`Plot:GetAppeal` off the tile
    /// export). [`Game::tile_appeal`] prefers it to the derivation from the
    /// six neighbours the board can see; empty on a native game.
    pub observed_appeal: Arc<BTreeMap<Pos, i32>>,
    /// The host's own `Plot:IsFreshWater()` per revealed plot, which
    /// `city_water` prefers to the river/lake/oasis derivation for a city
    /// centre. Exported as `fw` since the tiles export began and read by
    /// nothing until 2026-08-27.
    pub observed_fresh_water: Arc<BTreeMap<Pos, bool>>,
    /// A seat's tourism per turn as the host reports it — ours from the
    /// state's `tourism_per_turn`, a rival's from `rivals[].tourism`.
    /// `tourism_per_turn` prefers it; `tourism_per_turn_model` is the
    /// engine's own figure for the instrument that measures the gap.
    pub observed_tourism_per_turn: Arc<BTreeMap<usize, f64>>,
    /// What the host says a route a Trader could START would pay its origin,
    /// keyed by (origin, destination) — the shipped TradeRouteChooser's own
    /// `CalculateOriginYield…` sum, exported while a route slot is open.
    /// Distinct from [`Game::observed_route_yields`], which is for ACTIVE
    /// routes and stands in for the model inside `city_yields`; this one is
    /// read by the trader-destination chooser. A native game leaves it empty
    /// and fills it on each seat's decision view (`player_view/route_quotes.rs`).
    pub observed_route_options: Arc<BTreeMap<(u32, u32), crate::rules::Yields>>,
    /// The host's climate readings beyond the phase itself: the world's CO2,
    /// the temperature, the sea-level and disaster forecasts
    /// (`GameClimate`, the shipped ClimateScreen's reads). `None` on a native
    /// game or an export without it.
    pub observed_climate: Option<ObservedClimate>,
    /// Ground a HOST holds for somebody else and will not let this seat's units
    /// enter, for tiles whose owner [`Game::territory_owner_at`] cannot name.
    ///
    /// ★★★★★ THE MISSING MEMBER OF THE `blocked_*` FAMILY, AND THE COMMENT ON
    /// [`Game::blocked_policies`] already says which one it is: policies were
    /// "third behind **movement** and `no_params`". Movement is the largest
    /// refusal category in the ledger and it was the only one with no block set.
    ///
    /// The ordinary gate in `can_enter` reads `territory_owner_at`, which resolves
    /// a tile's owner through `owner_city -> cities -> owner`. A rival whose cities
    /// this seat has never SEEN has no city on the mirrored board, so their border
    /// resolves to `None` and reads as free ground. That is a closed loop: their
    /// border is invisible precisely because we cannot get past it to see the city
    /// that makes it.
    ///
    /// ⚠⚠⚠ Measured on live run `civvis-20260803T191900Z` (Rome, SETTLER, small).
    /// Scout `196608` reached offset (12,24) on **turn 42** and was ordered
    /// `MOVE_TO (11,24)` — one hex — on **74 separate turns** without ever moving;
    /// at t91 it was upgraded in place and the Skirmisher kept re-sending the same
    /// step. (11,24) is exported `o: 4`, Kongo's territory, and we were not at war
    /// and held no open borders. **81 of 670 `MOVE_TO` orders targeted foreign
    /// ground, every one of them Kongo's, and all 81 were counted `applied` —
    /// a blocked move is a silent no-op, not a refusal.**
    ///
    /// What it cost, in order: exploration flatlined at **283 of 3404 tiles (8.3%)**
    /// from turn 42; **zero rival cities were observed in 96 snapshots**; with no
    /// known enemy city `plan.target_city` stayed `None`, so `campaign` fell through
    /// to `peacetime_step` and all seven combat units garrisoned within three hexes
    /// of home; and `strategy=conquest` ran for forty turns with `war_legal=9` and
    /// **no war ever declared**. Of 35 walkable frontier tiles, 21 were sealed
    /// behind that border — including all six nearest the scout — while 14 neutral
    /// ones waited at distance 7, leading east into two thirds of an unseen map.
    ///
    /// Written fresh from the export every turn rather than accumulated, and never
    /// written for an owner this seat has access to, so declaring war opens the
    /// ground on the following turn instead of sealing our own invasion out.
    /// It is closed to this seat: on its observation (`observed_by`) it binds
    /// only this seat's units. See `Game::closed_borders_bind`.
    pub closed_borders: BTreeSet<Pos>,
    /// Ground a MET major civilization owns whose city attribution is unresolved
    /// to this seat. That means either no city of theirs is visible, or the plot
    /// sits on the fifth ownership ring of the nearest visible city, where the
    /// host cannot distinguish that city from a nearer one still in fog. Written
    /// fresh from the export every turn beside `closed_borders`, and empty on any
    /// board that is not a live mirror. A settle site beside such a border can sit
    /// under Loyalty pressure the forecast cannot count: run
    /// civvis-20260826T030045Z founded Lugdunum five tiles from a German border
    /// attributed to a city ten tiles away, read −22 Loyalty on its first export,
    /// and lost the undamaged city at t70. See `AdvancedAi::frontier_loyalty`.
    pub unseen_major_borders: BTreeSet<Pos>,
    /// How much sealed ground each MAJOR seat accounts for — the mirrored seat
    /// id against its tile count in [`Game::closed_borders`]. The set alone
    /// cannot answer the one question the passage-purchase lane asks: WHO to
    /// buy Open Borders from. Written fresh beside `closed_borders` on a live
    /// mirror and empty everywhere else; minors seal ground too but are never
    /// recorded here, because their passage is suzerainty, not a deal.
    pub sealed_border_owners: BTreeMap<usize, u32>,
    /// `(band owner, host)` pairs: the host keeps that seat's Rock Bands out
    /// of its land. A live mirror's reading of a rival's Music Censorship,
    /// which the export never shows: the host's own concert highlights name
    /// no stage in a rival's land although a finished World Wonder (a stage
    /// every band may play) stands there. Live 20261110T164254Z: Ethiopia
    /// slotted it the turn after our first concerts in its land, every band
    /// was then refused at its border for the rest of the game, and five
    /// bands played twice. Written fresh every turn by
    /// `mirror::band_closed_hosts`, and on a simulated seat's planning view by
    /// `player_view/concert_halls.rs`; empty on any other board. Read through
    /// [`Game::bars_foreign_rock_bands`].
    pub rock_band_barred_hosts: BTreeSet<(usize, usize)>,
    /// Active scored competitions supplied by a live Civilization VI host.
    /// Native games leave this empty, so host-only projects cannot leak into
    /// offline production menus.
    pub host_competitions: Arc<Vec<HostCompetition>>,
    /// ⭐ The harness switch `--rival-host-tactics` (`host_tactics.rs`): what
    /// a governed rival chair may not do this turn, set only for that chair's
    /// own turn and read by `apply`. Never saved, never set outside the
    /// harness, so every other game is byte for byte what it was.
    pub(crate) host_gate: Option<Box<crate::host_tactics::Gate>>,
}

impl std::ops::Deref for Game {
    type Target = HostMirror;

    fn deref(&self) -> &HostMirror {
        &self.host
    }
}

impl std::ops::DerefMut for Game {
    fn deref_mut(&mut self) -> &mut HostMirror {
        Arc::make_mut(&mut self.host)
    }
}

/// A unique unit that belongs to some of its civilization's leaders only.
pub(crate) struct LeaderUnit {
    pub(crate) civ: &'static str,
    pub(crate) unit: &'static str,
    pub(crate) replaces: &'static str,
    /// The leaders with the unit's `TRAIT_LEADER_UNIT_*` in the shipped data.
    leaders: &'static [&'static str],
}

/// ⚠ The other leaders train the ORDINARY unit. While our rules gave Harald
/// (Varangian) the Longship, Suleiman (Muhteşem) the Janissary, Elizabeth, Eleanor
/// and Victoria (Age of Steam) the Redcoat and Lincoln the Rough Rider, those seats
/// could train neither unit: 46 live games offered the unique one 0 times and the
/// ordinary one on 17,726 city turns, and it was never once built.
pub(crate) const LEADER_UNITS: [LeaderUnit; 5] = [
    LeaderUnit {
        civ: "America",
        unit: "rough_rider",
        replaces: "cuirassier",
        leaders: &["LEADER_T_ROOSEVELT", "LEADER_T_ROOSEVELT_ROUGHRIDER"],
    },
    LeaderUnit {
        civ: "Byzantium",
        unit: "tagma",
        replaces: "knight",
        leaders: &["LEADER_BASIL"],
    },
    LeaderUnit {
        civ: "England",
        unit: "redcoat",
        replaces: "line_infantry",
        leaders: &["LEADER_VICTORIA"],
    },
    LeaderUnit {
        civ: "Norway",
        unit: "viking_longship",
        replaces: "galley",
        leaders: &["LEADER_HARDRADA"],
    },
    LeaderUnit {
        civ: "Ottomans",
        unit: "janissary",
        replaces: "musketman",
        leaders: &["LEADER_SULEIMAN"],
    },
];

/// Whether `unit` is one [`LEADER_UNITS`] can hand back to the ordinary unit.
pub(crate) fn is_leader_unit(unit: Name) -> bool {
    LEADER_UNITS.iter().any(|row| unit.as_str() == row.unit)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "GameSer", into = "GameSer")]
pub struct Game {
    /// Shared with every clone/search branch of this game. A match gets one
    /// immutable snapshot because Gathering Storm randomizes its Future trees
    /// at setup. Native mirrors retain that baseline while replacing revealed
    /// research prerequisites with observations from the host's actual tree.
    pub rules: Arc<Rules>,
    /// Derived from the rest of the game, never saved, and safe to drop at
    /// any moment — it is only ever a shortcut to an answer the sweep would
    /// otherwise recompute.
    #[serde(skip)]
    vision: std::cell::RefCell<VisionCache>,
    /// Compact per-seat current-sight frames, keyed by the inputs that can
    /// change the answer.  Unlike the remembered-map cache this is only a
    /// read shortcut, so it is never serialized.
    #[serde(skip)]
    vision_frames: VisionFrameCache,
    /// Derived connectivity regions, same contract as `vision`: never saved,
    /// rebuilt on demand whenever the world moves under it.
    #[serde(skip)]
    routing: std::cell::RefCell<RoutingCache>,
    #[serde(skip)]
    route_scratch: std::cell::RefCell<RouteScratch>,
    /// Memoized read-only answers; see [`QueryCache`]. Never saved, with
    /// short-lived entries cleared by their guard, production catalogs cleared
    /// by a successful action, and the monopoly census cleared by actions that
    /// can change its inputs; empty in any clone.
    #[serde(skip)]
    query_memo: QueryCache,
    /// `rules` plus the synthetic unknown terrain, shared by every decision
    /// view, beside the ruleset it was built from. Never saved.
    #[serde(skip)]
    view_rules: std::cell::RefCell<Option<(Arc<Rules>, Arc<Rules>)>>,
    /// Raw next-turn attack reaches, shared by controller instances that read
    /// this exact board and by their speculative clones. The cache is keyed
    /// by the same complete board fingerprint that gates AI attack envelopes;
    /// it is never serialized and can always be discarded.
    #[serde(skip)]
    attack_reach_cache: Arc<std::sync::Mutex<AttackReachCache>>,
    /// The state of the world each seat's remembered map was last taken
    /// under, and the tiles it was taken over. Empty means "assume
    /// nothing".
    #[serde(skip)]
    remembered_under: SharedVec<Arc<MemoryUnder>>,
    /// Whether to keep each player's remembered map of fogged tiles and
    /// cities up to date.
    ///
    /// That memory feeds observations and the shared sight allies pool; no
    /// rule and no built-in agent reads it, so a search rolling positions
    /// forward can leave it untouched and reach the same outcome. Explored
    /// ground and Natural-Wonder discovery are kept regardless, because those
    /// do change the game. On by default; a caller that never reads fogged
    /// memory turns it off for a faster clone-and-step.
    #[serde(skip, default = "yes")]
    track_fog_memory: bool,
    /// Whether the narrated war ledger is re-synced after every successful
    /// action, so a spectator's war infobox stays live inside a turn. The
    /// ledger feeds observations and post-game reports, never a rule or a
    /// built-in agent, and every declaration, peace, and turn boundary still
    /// syncs it unconditionally — switching this off only trades mid-turn
    /// freshness for skipping an at_war clone, an uncached suzerain poll of
    /// every minor, and a military_power walk per participant, once per
    /// action. On by default; headless rollouts turn it off.
    #[serde(skip, default = "yes")]
    track_war_ledger: bool,
    /// What this world is *for*. The authoritative game and every sequential
    /// game run `Off`. The simultaneous driver marks its scaffolding worlds —
    /// the rolling prepare world and each seat's private planning copy — so
    /// their `EndTurn` closes can skip work whose results nothing will ever
    /// read. The committed game never carries a role, so nothing here can
    /// reach an authoritative byte; see the `do_end_turn` branches.
    #[serde(skip)]
    planning_role: PlanningRole,
    /// The seat this board is an observation of, if it is one: its decision
    /// view (`player_decision_view`) or the live seat's planning board
    /// (`mark_observed_by`). Every rival unit on such a board is one the seat
    /// saw when the board was taken. See `rival_unit_sight`.
    #[serde(skip)]
    observed_by: Option<usize>,
    /// On a seat's decision view, what a concert at each revealed rival
    /// district would play for: the best concert building standing there.
    /// The view's rival cities carry no buildings. Empty on the committed
    /// board. See `player_view/concert_halls.rs`.
    #[serde(skip)]
    concert_halls: BTreeMap<Pos, f64>,
    /// On a seat's decision view, the seat and the Luxuries it enjoys that
    /// the view's own tiles do not show: its client city-states'. `None` on
    /// the committed board. See `player_view/client_luxuries.rs`.
    #[serde(skip)]
    client_luxuries: Option<(usize, Arc<BTreeSet<Name>>)>,
    /// What every met rival would pay the observing seat for its goods and
    /// ask for its own, on a trade turn's planning view. `None` elsewhere.
    /// See `player_view/deal_quotes.rs`.
    #[serde(skip)]
    deal_quotes: Option<(usize, Vec<QuickDeal>)>,
    /// The treaties each met rival could sign with the observing seat, on its
    /// planning view. `None` elsewhere. See `player_view/treaty_terms.rs`.
    #[serde(skip)]
    treaty_terms: Option<(usize, BTreeMap<usize, player_view::TreatyTerms>)>,
    /// AI turns apply many actions synchronously, with no observer able to
    /// read the half-finished position. Coalesce their full-empire visibility
    /// refreshes and publish the same final observation once at the boundary.
    #[serde(skip)]
    visibility_batch: VisibilityBatch,
    /// A disposable search branch never publishes a player observation. Its
    /// actions still run the full rules, but skipping reveal/contact/snapshot
    /// maintenance keeps those branches from copying fog memory and doing
    /// visibility sweeps that no caller can read.
    #[serde(skip)]
    visibility_suppressed: bool,
    pub rng: Rng,
    pub seed: u64,
    /// Key into `rules.difficulties`. Prince is the unhandicapped reference.
    pub difficulty: String,
    /// Key into `rules.difficulties` for the barbarian seat's raid band and
    /// spawn cadence, independent of the seat's rung; a save without it
    /// plays Emperor barbarians. See [`default_barbarian_difficulty`].
    #[serde(default = "default_barbarian_difficulty")]
    pub barbarian_difficulty: String,
    /// Key into `rules.speeds`. Scales everything bought with a yield.
    pub speed: String,
    /// Mods this game was created under. A save carries them so a mismatched
    /// ruleset can be reported rather than silently changing the rules.
    pub mods: Vec<String>,
    /// Seats played by a person rather than by an agent. Difficulty hands its
    /// bonuses to the AI seats above Prince and to these seats below it; an
    /// all-agent game leaves this empty, which is why headless simulation is
    /// unaffected by the setting unless a seat is declared human.
    pub human_seats: BTreeSet<usize>,
    /// Major seats that take no handicap at all at this rung — neither the
    /// AI's bonuses nor a human's. See `Game::handicap_exempt`. Must be set
    /// here rather than on the built world because the bonus start units
    /// are placed during setup.
    #[serde(default)]
    pub handicap_exempt: BTreeSet<usize>,
    /// Major seats dealt their own place on the scale of cheating, 0 to 6.
    /// See `GameOptions::seat_cheat_levels`. Empty in every save written
    /// before this field existed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub seat_cheat_levels: BTreeMap<usize, usize>,
    /// The rung whose yield bonus the AI seats play, when it is not the
    /// game's own. See `GameOptions::ai_yield_rung`. `None` in every save
    /// written before this field existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_yield_rung: Option<String>,
    /// The space-project cost the handicapped AI seats pay, in percent. See
    /// `GameOptions::ai_space_project_cost_pct`. `None` in every save written
    /// before this field existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_space_project_cost_pct: Option<u32>,
    /// The late Science the handicapped AI seats keep, in percent. See
    /// `GameOptions::ai_late_science_pct`. `None` in older saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_late_science_pct: Option<u32>,
    /// Where the handicapped AI seats' yields stand on the live curve. See
    /// `GameOptions::ai_yield_curve`. `None` in older saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_yield_curve: Option<RivalYieldCurve>,
    /// The techs a handicapped AI major needs before a space project. See
    /// `GameOptions::ai_space_tech_floor`. `None` in older saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_space_tech_floor: Option<u32>,
    /// `GameOptions::ai_luxury_sale_pct`. `None` in older saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_luxury_sale_pct: Option<u32>,
    /// `GameOptions::ai_leaves_the_statue`. `false` in older saves.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ai_leaves_the_statue: bool,
    /// `GameOptions::ai_statue_opens`. `None` in older saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_statue_opens: Option<u32>,
    /// `GameOptions::ai_contests_diplomacy`. `false` in older saves.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ai_contests_diplomacy: bool,
    /// `GameOptions::ai_theological_attack_pct`. `None` in older saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_theological_attack_pct: Option<(u8, u8)>,
    /// The published game whose rules this world is played by. Kept on the
    /// save alongside the rest of the setup so a restart offers what was
    /// actually played, rather than today's default.
    #[serde(default)]
    pub base_ruleset: BaseRuleset,
    /// How far into history this world opened, as an era of
    /// [`crate::rules::ERA_NAMES`]. Kept on the save alongside the rest of the
    /// setup so a restart offers what was actually played.
    #[serde(default)]
    pub start_era: usize,
    /// Which rules the far end of this game is played by. Kept on the save
    /// because it selects the ruleset itself: a match loaded on a later build
    /// must be rebuilt on the rules it was started under.
    #[serde(default)]
    pub future_era: FutureEra,
    /// Whether this game's seats act sequentially or plan simultaneously.
    /// Kept on the save so a resumed game keeps the regime it was played
    /// under, and so a finished run's record says which game it was. It does
    /// not change `Game::apply` semantics — only how a driver consults the
    /// seats — which is why nothing else in this struct reads it.
    #[serde(default)]
    pub turn_structure: TurnStructure,
    /// The Moon's ore, by resource: one body, one set of piles, shared by
    /// everybody who gets a mass driver over it. Rolled at setup only when the
    /// ruleset gives a resource a lunar deposit, so a classic game carries an
    /// empty map here and never looks at the Moon at all.
    #[serde(default)]
    pub moon_deposits: CowMap<Name, f64>,
    pub map_script: MapScript,
    /// Random-leader roster chosen when this world was created. It remains on
    /// the save so a restart can faithfully offer the same setup.
    pub leader_pool: LeaderPool,
    /// Whether the world was rolled with cold ends. The shape it was rolled on
    /// is on the map itself (`map.topology`), and the climate this chose is
    /// baked into the terrain — this is kept so that a loaded game can still
    /// say what it was set up with, and offer the same world again.
    pub map_poles: MapPoles,
    pub game_speed: GameSpeed,
    pub max_turns: u32,
    pub turn: u32,
    pub current: usize,
    pub winner: Option<usize>,
    pub victory_type: Option<String>,
    /// The result of the game that was already decided, kept when somebody
    /// chose to play on past it. History still has its victor even though the
    /// world is live again; `winner` is `None` while the extension runs.
    #[serde(default)]
    pub decided: Option<Decided>,
    pub victory_conditions: VictoryConditions,
    /// The Mercy Rule threshold this world was set up with, if any. Absent
    /// in saves written before the rule existed, all of which play to the
    /// natural end.
    #[serde(default)]
    pub mercy_rule: Option<f64>,
    /// The open victory lanes the Mercy Rule's winner led when the odds
    /// crossed, read at the crossing because the board that produced them
    /// stops changing the moment the game does. Empty for every other ending
    /// and for a mercy crossing on a seat with no race progress at all; see
    /// [`mercy_label`] for what it is written as.
    #[serde(default)]
    pub mercy_lanes: Vec<String>,
    /// How many distinct victory types a winner must hold. Zero or one — and
    /// every save written before the option existed — is the stock game; see
    /// [`Self::effective_required_victories`].
    #[serde(default)]
    pub required_victory_types: usize,
    /// What this arena grants its two sides each turn. Meaningless on a
    /// world, and absent from saves written before the arena had an economy —
    /// those load as the stock grant, which no world ever reads.
    #[serde(default)]
    pub tactics: TacticsRules,
    /// Where each side's flag stands on a capture-the-flag arena, by the
    /// seat that owns it.
    ///
    /// A flag stands where that side's city would have stood, because it is
    /// what the city was replaced by: the thing the side holds and the other
    /// side is trying to take. Taking an **enemy** flag's tile wins the
    /// battle outright; standing on your own does nothing, which is what
    /// makes defending one meaningful. Empty on every world and on every
    /// arena whose match did not ask for flags, and on saves written before
    /// the shape existed.
    #[serde(default)]
    pub arena_flags: CowMap<usize, Pos>,
    /// The victory types each seat has banked under Require-N, by player id.
    #[serde(default)]
    pub victories_won: CowMap<usize, BTreeSet<String>>,
    pub next_id: u32,
    pub map: WorldMap,
    pub players: Players,
    pub units: Units,
    pub spies: CowMap<u32, Spy>,
    pub cities: Cities,
    pub at_war: BTreeSet<(usize, usize)>,
    /// The turn each peace treaty runs until, keyed by signatory pair. War
    /// cannot be declared again before it expires — the shipped
    /// `DIPLOMACY_PEACE_MIN_TURNS`.
    pub peace_treaties: CowMap<(usize, usize), u32>,
    /// Running chronicle of every war in progress, keyed by belligerent pair.
    pub wars: CowMap<(usize, usize), WarRecord>,
    /// What happened, for whoever watches: the event log, ended wars, nuclear
    /// strikes, the siege census, the result screen's yields, and units'
    /// recent walks. The rules write it and
    /// never read it back (`docs/CORE_STATE.md`), so it is not part of the
    /// world a fork has to copy: every record is shared until written.
    pub chronicle: Chronicle,
    pub barb_pid: Option<usize>,
    pub barb_camps: CowMap<Pos, u32>,
    /// Coastal camps are naval outposts; the set is persisted so a camp does
    /// not change type merely because a save was loaded on another turn.
    #[serde(default)]
    pub barb_naval_camps: CowSet<Pos>,
    /// The fortified anti-cavalry unit initially assigned to each camp.
    /// Keeping its id lets camp cleanup remove stale ownership cleanly.
    #[serde(default)]
    pub barb_camp_guards: CowMap<Pos, u32>,
    pub barb_scout_homes: CowMap<u32, Pos>,
    /// Raiders remember the outpost that raised them. A nearby second camp
    /// must not silently redirect a party that was sent somewhere else.
    #[serde(default)]
    pub barb_raider_homes: CowMap<u32, Pos>,
    pub barb_scout_targets: CowMap<u32, Pos>,
    pub barb_camp_targets: CowMap<Pos, Pos>,
    /// The turn each raiding camp calls its party home, whatever it achieved.
    pub barb_alerted_until: CowMap<Pos, u32>,
    /// How far each camp's raid has got (`barbarians/raids.rs`).
    pub barb_raid_stages: CowMap<Pos, BarbRaidStage>,
    /// How ready each camp is to raid (`BARBARIAN_BOLDNESS_*`).
    pub barb_boldness: CowMap<Pos, i32>,
    /// The turn each camp next raises a unit of its own accord
    /// (`BarbarianTribes.TurnsToWarriorSpawn`).
    pub barb_next_recruit: CowMap<Pos, u32>,
    /// Every plot a camp has been seated on, cleared camps included: a new one
    /// goes as far from all of them as it can.
    pub barb_camp_sites: CowMap<Pos, u32>,
    pub routes: Vec<TradeRoute>,
    pub world_era: usize,
    /// Turn `world_era` last changed. Shipped `Eras_XP1.GameEraMinimumTurns`
    /// holds an era open for 40 standard turns before the next one may start.
    pub world_era_since: u32,
    /// Turn on which the active next-era countdown expires.
    #[serde(default)]
    pub world_era_countdown_end: Option<u32>,
    /// Irreversible Gathering Storm climate phase, from 0 (pre-warming) to 7.
    pub climate_phase: u8,
    /// Tiles of Woods, Rainforest and Marsh the world began with
    /// (`deforestation.rs`). Zero in a save from before they were counted.
    pub forest_at_start: u32,
    /// The points given so far for the forest lost, and the turns they were
    /// given on.
    pub deforestation_points: i32,
    pub deforestation_turns: u32,
    /// Meteor showers landed so far - the Apocalypse pack budgets a fixed
    /// number per game.
    #[serde(default)]
    pub meteor_strikes: u32,
    /// The lobby's disaster-intensity setting, 0 (none) to 4 (hyperreal).
    #[serde(default = "default_disaster_intensity")]
    pub disaster_intensity: u8,
    /// Chaos Monkey's dial: how many times as often every class of random
    /// disaster strikes as the intensity setting alone would have it. One is
    /// the game as Gathering Storm ships it; the lobby's top setting,
    /// hyperreal, is 2.75 times standard, and this goes on from there
    /// (`Game::disaster_rate`). It is read on every turn's roll, so it may be
    /// turned mid-game, and a save carries it only when it is not one.
    #[serde(default = "default_disaster_frequency")]
    pub disaster_frequency: f64,
    /// The New Frontier game modes this lobby switched on. Empty is the stock
    /// Gathering Storm ruleset, which is what a tournament lobby plays.
    #[serde(default)]
    pub game_modes: CowSet<String>,
    /// Storm systems currently crossing the map.
    #[serde(default)]
    pub storms: Vec<Storm>,
    /// Droughts in progress, with the tiles they hold and when they lift.
    #[serde(default)]
    pub droughts: Vec<Drought>,
    /// Forest and jungle tiles burning or burnt, each with the turn it caught.
    #[serde(default)]
    pub fires: Vec<Fire>,
    /// Every black swan struck on this world, oldest first and bounded, with
    /// what of each is still going on (`game/black_swan.rs`). Empty in every
    /// game nobody struck one on.
    #[serde(default)]
    pub black_swans: Vec<BlackSwan>,
    /// Retired named Great People leave the global market permanently.
    pub retired_great_people: CowSet<String>,
    /// Recruitment price fixed when each named person enters the market.
    /// Ahead-of-world-era surcharges therefore do not fall while an offer is
    /// waiting, and save/load preserves the quoted price.
    pub great_person_offer_costs: CowMap<String, f64>,
    pub pending_deals: Vec<DiplomaticDeal>,
    pub active_trade_deals: Vec<ActiveTradeDeal>,
    pub next_deal_id: u32,
    pub congress: Option<CongressSession>,
    /// Next opening of a regular Online session. A Special Session can
    /// move it away from both Medieval entry and a calendar multiple.
    next_regular_congress: Option<u32>,
    pub active_congress_effects: Vec<CongressEffect>,
    /// The scored competition CIVVIS is running itself, if any. See
    /// [`Competition`].
    #[serde(default)]
    pub competition: Option<Competition>,
    /// The Aid Requests that passed their vote. They run beside the Congress's
    /// competition, and beside each other when two civilizations asked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aid_requests: Vec<Competition>,
    /// First turn each kind may run again: `LockoutTime`, which counts real
    /// turns at every speed. By kind for the Congress's competitions, and by
    /// kind and target for Aid Requests and Religious Emergencies.
    #[serde(default)]
    pub competition_lockout_until: CowMap<String, u32>,
    /// Whether this game runs its own scored competitions, as every game of
    /// Civilization VI does. Only a mirror of a live game is without them: its
    /// host runs them, and tells it of them in `host_competitions`. A save from
    /// before 2026-12-24 keeps the rules it was played under.
    #[serde(default)]
    pub native_competitions: bool,
    /// Turn the last Special Session was seated. Shipped
    /// `WORLD_CONGRESS_MIN_TIME_BETWEEN_SPECIAL_SESSIONS` holds the next one
    /// off for 15 standard-scaled turns. Saves from before this field start
    /// at zero, which only ever lets one extra early Session through.
    #[serde(default)]
    pub last_special_session: u32,
    pub pending_emergencies: Vec<EmergencyProposal>,
    pub active_emergencies: Vec<Emergency>,
    /// The units on each tile, in the order they arrived. Asked about one
    /// tile at a time by every movement flood, zone-of-control test and combat
    /// reach, so it is hashed rather than ordered: nothing iterates it.
    occ: pos_map::UnitIndex,
    /// The city on each city-centre tile. Hashed for the same reason.
    city_by_pos: pos_map::CityIndex,
    /// Every successfully applied action, in order — the game is exactly
    /// f(seed+params, log), so this is the replay/desync-detection record.
    /// Runtime-only (not in saves yet).
    pub log: crate::actionlog::ActionLog,
    /// Everything a mirrored seat was told by the Civilization VI game it
    /// plays in (`observed_*`, `host_*`, `blocked_*` and the host's
    /// switches): read by the rules only when a host supplied it, empty in
    /// self-play, and no part of the world (`docs/CORE_STATE.md`). One
    /// shared pointer, copied only when a fork writes a host fact; every
    /// field keeps its old name through `Deref`, so `game.observed_score`
    /// still reads it.
    pub host: Arc<HostMirror>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TradeRoute {
    pub origin: u32,
    pub dest: u32,
    pub owner: usize,
    pub ends: u32,
}

/// One of Gathering Storm's four terrain-bound storm systems. Unlike every
/// other disaster a storm is not over when it lands: it drifts across the map
/// for three turns, so it is state rather than an event.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Storm {
    /// The disaster class, and so the key into `rules.disasters`.
    pub kind: String,
    pub pos: Pos,
    /// Index into [`hex::DIRS`]; a storm holds its course.
    pub heading: usize,
    pub severity: u8,
    /// The turn the system dissipates.
    pub ends: u32,
}

/// The turn a host answered on, and its levy price: `None` is a refusal.
pub type ObservedLevyQuote = (u32, Option<f64>);

/// One target's current native declaration observations. Unknown types are not
/// permissions; a snapshot without this record retains legacy model semantics.
#[derive(Clone, Debug, Default)]
pub struct ObservedWarTypes {
    pub turn: u32,
    pub permissions: BTreeMap<String, bool>,
}

/// The host's climate readings a mirrored board carries beside its phase —
/// `GameClimate` as the shipped ClimateScreen reads it. Each field is `None`
/// where the accessor was missing on the host's ruleset.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ObservedClimate {
    /// Degrees above the starting baseline (`GetTemperatureChange`).
    #[serde(default)]
    pub temperature: Option<f64>,
    /// Every civilization's CO2 together (`GetTotalCO2Footprint`), which
    /// [`Game::global_co2_emissions`] prefers to the board's own sum.
    #[serde(default)]
    pub co2_total: Option<f64>,
    /// What every other civilization emitted together a turn lately. The host
    /// charges Favor for emissions above the average civilization's, and a
    /// mirrored rival burns nothing of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub co2_rivals_per_turn: Option<f64>,
    /// Turns until the next sea-level rise (`GetNextSeaLevelRiseTurns`).
    #[serde(default)]
    pub sea_level_turns: Option<i64>,
    /// Tiles the sea has flooded so far (`GetTilesFlooded`).
    #[serde(default)]
    pub tiles_flooded: Option<i64>,
    /// Per-turn percent chance of a storm, a river flood and a drought.
    #[serde(default)]
    pub storm_pct: Option<f64>,
    #[serde(default)]
    pub flood_pct: Option<f64>,
    #[serde(default)]
    pub drought_pct: Option<f64>,
}

/// A drought in progress. Droughts are the longest-lived disaster, so the
/// tiles they cover are remembered until the rain returns.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Drought {
    pub tiles: Vec<Pos>,
    pub severity: u8,
    pub ends: u32,
}

/// The five Gathering Storm disaster-intensity settings, as a multiplier on
/// every class's per-game rate. Zero is the lobby's "no disasters"; the rest
/// climb the way the shipped intensity ladder does.
const DISASTER_INTENSITY_SCALE: [f64; 5] = [0.0, 0.5, 1.0, 1.75, 2.75];

/// Which half of a tile's permanent disaster fertility a roll landed on.
/// `RandomEvent_Yields` rates Food and Production separately, and the tile
/// holds them separately (`Tile::disaster_food`, `Tile::disaster_production`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fertility {
    Food,
    Production,
}

/// The share of the map's volcanoes that are active at each intensity — the
/// shipped 45%-to-95% band.
const ACTIVE_VOLCANO_SHARE: [f64; 5] = [0.0, 0.45, 0.62, 0.79, 0.95];

/// How much each irreversible climate phase raises disaster frequency, and how
/// much it pushes severity toward the top tier.
const CLIMATE_DISASTER_SCALE: f64 = 0.125;
const CLIMATE_SEVERITY_BIAS: f64 = 0.15;

/// The most permanent Food repeated disasters can leave on one tile.
const DISASTER_FERTILITY_CAP: f64 = 3.0;

/// The world era Heartbeat of Steam starts paying for buildings in.
const INDUSTRIAL_ERA: usize = 4;

/// Gathering Storm's default disaster intensity: the middle of the five.
pub const DEFAULT_DISASTER_INTENSITY: u8 = 2;

fn default_disaster_intensity() -> u8 {
    DEFAULT_DISASTER_INTENSITY
}

/// Disasters as often as the intensity setting says, and no more: the game
/// as shipped. See [`Game::disaster_frequency`].
pub const DEFAULT_DISASTER_FREQUENCY: f64 = 1.0;

/// The most Chaos Monkey's dial may ask for. At a thousand times the
/// standard game a 250-turn world takes over two hundred disasters a turn,
/// which is past anything worth watching and still a bounded turn.
pub const MAX_DISASTER_FREQUENCY: f64 = 1000.0;

fn default_disaster_frequency() -> f64 {
    DEFAULT_DISASTER_FREQUENCY
}

fn is_default_disaster_frequency(frequency: &f64) -> bool {
    *frequency == DEFAULT_DISASTER_FREQUENCY
}

#[derive(Clone, Serialize, Deserialize)]
struct GameSer {
    seed: u64,
    /// The concrete Future-era graph rolled at setup. Old saves did not carry
    /// it and deterministically regenerate from their seed; new saves keep it
    /// so an engine update cannot reroll a match in progress.
    #[serde(default)]
    future_tree_layout: Option<FutureTreeLayout>,
    /// Native revealed prerequisites are observations, not a new generated
    /// two-column layout. Keep them separate so partial revelations round-trip.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    host_research_prerequisites: BTreeMap<Name, Vec<Name>>,
    /// Zero means the save predates persistent last-seen snapshots. Current
    /// saves must load their memories verbatim so deserialization is pure.
    #[serde(default)]
    visibility_memory_version: u8,
    #[serde(default = "default_difficulty")]
    difficulty: String,
    #[serde(default = "default_barbarian_difficulty")]
    barbarian_difficulty: String,
    #[serde(default = "default_speed")]
    speed: String,
    #[serde(default)]
    human_seats: BTreeSet<usize>,
    #[serde(default)]
    handicap_exempt: BTreeSet<usize>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    seat_cheat_levels: BTreeMap<usize, usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_yield_rung: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_space_project_cost_pct: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_late_science_pct: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_yield_curve: Option<RivalYieldCurve>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_space_tech_floor: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_luxury_sale_pct: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ai_leaves_the_statue: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_statue_opens: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ai_contests_diplomacy: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ai_theological_attack_pct: Option<(u8, u8)>,
    #[serde(default)]
    events: Vec<Event>,
    #[serde(default)]
    base_ruleset: BaseRuleset,
    /// Absent in saves written before a game could open anywhere but the
    /// Ancient era, which is exactly what the default is.
    #[serde(default)]
    start_era: usize,
    /// Absent in saves written before the Future Era was a choice, all of
    /// which were played on the classic one.
    #[serde(default)]
    future_era: FutureEra,
    /// Absent in saves written before turn structure was a choice, all of
    /// which were sequential.
    #[serde(default)]
    turn_structure: TurnStructure,
    /// Absent in every classic save, and in a modified one that has not been
    /// rolled yet.
    #[serde(default)]
    moon_deposits: BTreeMap<Name, f64>,
    #[serde(default)]
    map_script: MapScript,
    #[serde(default)]
    leader_pool: LeaderPool,
    /// Absent in saves written before the poles became a choice, which were
    /// all rolled with them.
    #[serde(default)]
    map_poles: MapPoles,
    #[serde(default)]
    game_speed: GameSpeed,
    #[serde(default)]
    mods: Vec<String>,
    max_turns: u32,
    turn: u32,
    current: usize,
    winner: Option<usize>,
    victory_type: Option<String>,
    #[serde(default)]
    decided: Option<Decided>,
    #[serde(default)]
    victory_conditions: VictoryConditions,
    #[serde(default)]
    mercy_rule: Option<f64>,
    #[serde(default)]
    mercy_lanes: Vec<String>,
    #[serde(default)]
    required_victory_types: usize,
    #[serde(default)]
    tactics: TacticsRules,
    #[serde(default)]
    arena_flags: BTreeMap<usize, Pos>,
    #[serde(default)]
    victories_won: BTreeMap<usize, BTreeSet<String>>,
    next_id: u32,
    rng: Rng,
    at_war: Vec<(usize, usize)>,
    #[serde(default)]
    observed_military_power: BTreeMap<usize, f64>,
    #[serde(default)]
    host_unit_facts: BTreeMap<u32, HostUnitFacts>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    host_inbound_spy_posts: BTreeSet<u32>,
    #[serde(default)]
    host_maintenance: BTreeMap<usize, HostMaintenance>,
    #[serde(default)]
    observed_score: BTreeMap<usize, i64>,
    #[serde(default)]
    observed_rival_wars: BTreeSet<(usize, usize)>,
    #[serde(default)]
    observed_person_rivals: BTreeSet<usize>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    observed_rival_cards: BTreeSet<(usize, PreviewedCard)>,
    #[serde(default)]
    observed_fellow_seats: BTreeSet<usize>,
    #[serde(default)]
    observed_city_palaces: BTreeMap<u32, bool>,
    #[serde(default)]
    observed_city_religion_markers: BTreeSet<u32>,
    #[serde(default)]
    observed_city_faiths: BTreeMap<u32, Vec<ObservedCityFaith>>,
    #[serde(default)]
    observed_strategic_income_adjustments: BTreeMap<usize, BTreeMap<Name, f64>>,
    #[serde(default)]
    observed_trade_capacity: BTreeMap<usize, i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    observed_spy_capacity: Option<i64>,
    #[serde(default)]
    observed_leader_types: BTreeMap<usize, String>,
    #[serde(default)]
    observed_yield_adjustments: BTreeMap<usize, crate::rules::Yields>,
    #[serde(default)]
    observed_public_empire_stats: BTreeMap<usize, ObservedPublicEmpireStats>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    unseen_city_owners: BTreeSet<usize>,
    #[serde(default)]
    observed_majority_religion: BTreeMap<usize, String>,
    /// A list, not a map: JSON cannot key an object by a tuple.
    #[serde(default)]
    observed_visiting_tourists: Vec<((usize, usize), i64)>,
    #[serde(default)]
    observed_city_yield_adjustments: BTreeMap<u32, crate::rules::Yields>,
    #[serde(default)]
    observed_city_amenity_adjustments: BTreeMap<u32, i64>,
    #[serde(default)]
    observed_city_housing_adjustments: BTreeMap<u32, f64>,
    /// A list, not a map: JSON cannot key an object by a tuple.
    #[serde(default)]
    observed_tile_yield_adjustments: Vec<(Pos, crate::rules::Yields)>,
    #[serde(default)]
    observed_route_posts: Vec<((u32, u32), (i64, i64))>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    great_commanders: Vec<GreatCommander>,
    #[serde(default)]
    observed_great_work_housing: Option<BTreeMap<u32, BTreeMap<String, usize>>>,
    #[serde(default)]
    observed_route_yields: Vec<((u32, u32), crate::rules::Yields)>,
    #[serde(default)]
    observed_incoming_route_deltas: BTreeMap<u32, (i64, i64)>,
    #[serde(default)]
    observed_route_options: Vec<((u32, u32), crate::rules::Yields)>,
    #[serde(default)]
    observed_appeal: Vec<(Pos, i32)>,
    #[serde(default)]
    observed_fresh_water: Vec<(Pos, bool)>,
    #[serde(default)]
    observed_tourism_per_turn: Vec<(usize, f64)>,
    #[serde(default)]
    observed_climate: Option<ObservedClimate>,
    #[serde(default)]
    observed_city_worked_tiles: BTreeMap<u32, Vec<Pos>>,
    #[serde(default)]
    observed_city_specialists: BTreeMap<u32, Vec<String>>,
    #[serde(default)]
    observed_city_loyalty_per_turn: BTreeMap<u32, f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    observed_settlement_loyalty: Option<NativeSettlementPressure>,
    #[serde(default)]
    observed_city_strength: BTreeMap<u32, f64>,
    #[serde(default)]
    observed_city_ranged_strength: BTreeMap<u32, f64>,
    #[serde(default)]
    observed_city_max_wall_hp: BTreeMap<u32, i32>,
    #[serde(default)]
    peace_treaties: Vec<((usize, usize), u32)>,
    #[serde(default)]
    wars: Vec<((usize, usize), WarRecord)>,
    #[serde(default)]
    concluded_wars: Vec<WarRecord>,
    #[serde(default)]
    nuclear_strikes: Vec<NuclearStrike>,
    #[serde(default)]
    turn_stats: Vec<TurnStats>,
    #[serde(default)]
    unit_move_trails: Vec<UnitMoveTrail>,
    #[serde(default)]
    barb_pid: Option<usize>,
    #[serde(default)]
    barb_camps: Vec<(Pos, u32)>,
    #[serde(default)]
    barb_naval_camps: Vec<Pos>,
    #[serde(default)]
    barb_camp_guards: Vec<(Pos, u32)>,
    #[serde(default)]
    barb_scout_homes: BTreeMap<u32, Pos>,
    #[serde(default)]
    barb_raider_homes: BTreeMap<u32, Pos>,
    #[serde(default)]
    barb_scout_targets: BTreeMap<u32, Pos>,
    #[serde(default)]
    barb_camp_targets: Vec<(Pos, Pos)>,
    #[serde(default)]
    barb_alerted_until: Vec<(Pos, u32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    barb_raid_stages: Vec<(Pos, BarbRaidStage)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    barb_boldness: Vec<(Pos, i32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    barb_next_recruit: Vec<(Pos, u32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    barb_camp_sites: Vec<(Pos, u32)>,
    #[serde(default)]
    routes: Vec<TradeRoute>,
    #[serde(default)]
    world_era: usize,
    #[serde(default)]
    world_era_since: u32,
    #[serde(default)]
    world_era_countdown_end: Option<u32>,
    #[serde(default)]
    climate_phase: u8,
    #[serde(default)]
    forest_at_start: u32,
    #[serde(default)]
    deforestation_points: i32,
    #[serde(default)]
    deforestation_turns: u32,
    #[serde(default)]
    meteor_strikes: u32,
    #[serde(default = "default_disaster_intensity")]
    disaster_intensity: u8,
    #[serde(
        default = "default_disaster_frequency",
        skip_serializing_if = "is_default_disaster_frequency"
    )]
    disaster_frequency: f64,
    #[serde(default)]
    game_modes: BTreeSet<String>,
    #[serde(default)]
    storms: Vec<Storm>,
    #[serde(default)]
    droughts: Vec<Drought>,
    #[serde(default)]
    fires: Vec<Fire>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    black_swans: Vec<BlackSwan>,
    #[serde(default)]
    retired_great_people: BTreeSet<String>,
    #[serde(default)]
    great_person_offer_costs: BTreeMap<String, f64>,
    #[serde(default)]
    pending_deals: Vec<DiplomaticDeal>,
    #[serde(default)]
    active_trade_deals: Vec<ActiveTradeDeal>,
    #[serde(default = "one_u32")]
    next_deal_id: u32,
    #[serde(default)]
    congress: Option<CongressSession>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next_regular_congress: Option<u32>,
    #[serde(default)]
    active_congress_effects: Vec<CongressEffect>,
    #[serde(default)]
    host_competitions: Vec<HostCompetition>,
    #[serde(default)]
    competition: Option<Competition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    aid_requests: Vec<Competition>,
    #[serde(default)]
    competition_lockout_until: BTreeMap<String, u32>,
    #[serde(default)]
    native_competitions: bool,
    #[serde(default)]
    last_special_session: u32,
    #[serde(default)]
    pending_emergencies: Vec<EmergencyProposal>,
    #[serde(default)]
    active_emergencies: Vec<Emergency>,
    map: WorldMap,
    players: Vec<Player>,
    units: Vec<Unit>,
    #[serde(default)]
    spies: Vec<Spy>,
    cities: Vec<City>,
}

impl From<GameSer> for Game {
    fn from(s: GameSer) -> Game {
        let needs_visibility_backfill = s.visibility_memory_version == 0;
        let has_unknown_terrain = s.map.tiles.values().any(|tile| tile.terrain == "unknown");
        let seated_identities: Vec<String> = s
            .players
            .iter()
            .filter(|player| player.is_major())
            .map(|player| player.civ.clone())
            .collect();
        let mut rules = Rules::for_game(s.seed, s.future_tree_layout.as_ref(), s.future_era);
        if has_unknown_terrain {
            // Mirror-only terrain is injected after normal ruleset loading so it
            // survives a save round trip without changing the audited fingerprint.
            Arc::make_mut(&mut rules).enable_unknown_terrain();
        }
        if seated_identities
            .iter()
            .any(|civ| !leader_roster::uses_civ6_mechanics(civ))
        {
            leader_roster::install_neutral_identities(
                Arc::make_mut(&mut rules),
                &seated_identities,
            );
        }
        // Both speed representations exist for save compatibility. Prefer an
        // explicit ruleset speed, except when loading an older map-script save
        // whose absent string field defaulted to Standard.
        let (speed, game_speed) = if s.speed == "standard" && s.game_speed != GameSpeed::Standard {
            (s.game_speed.id().to_string(), s.game_speed)
        } else {
            let game_speed = GameSpeed::from_id(&s.speed).unwrap_or(s.game_speed);
            (game_speed.id().to_string(), game_speed)
        };
        let mut g = Game {
            rules,
            vision: std::cell::RefCell::new(VisionCache::default()),
            vision_frames: VisionFrameCache::default(),
            routing: std::cell::RefCell::new(RoutingCache::default()),
            route_scratch: std::cell::RefCell::new(RouteScratch::default()),
            query_memo: QueryCache::default(),
            view_rules: Default::default(),
            attack_reach_cache: Arc::new(std::sync::Mutex::new(AttackReachCache::default())),
            remembered_under: SharedVec::default(),
            track_fog_memory: true,
            track_war_ledger: true,
            planning_role: PlanningRole::Off,
            observed_by: None,
            concert_halls: BTreeMap::new(),
            client_luxuries: None,
            deal_quotes: None,
            treaty_terms: None,
            visibility_batch: VisibilityBatch::default(),
            visibility_suppressed: false,
            rng: s.rng,
            seed: s.seed,
            difficulty: s.difficulty,
            barbarian_difficulty: s.barbarian_difficulty,
            speed,
            human_seats: s.human_seats,
            handicap_exempt: s.handicap_exempt,
            seat_cheat_levels: s.seat_cheat_levels,
            ai_yield_rung: s.ai_yield_rung,
            ai_space_project_cost_pct: s.ai_space_project_cost_pct,
            ai_late_science_pct: s.ai_late_science_pct,
            ai_yield_curve: s.ai_yield_curve,
            ai_space_tech_floor: s.ai_space_tech_floor,
            ai_luxury_sale_pct: s.ai_luxury_sale_pct,
            ai_leaves_the_statue: s.ai_leaves_the_statue,
            ai_statue_opens: s.ai_statue_opens,
            ai_contests_diplomacy: s.ai_contests_diplomacy,
            ai_theological_attack_pct: s.ai_theological_attack_pct,
            mods: s.mods,
            base_ruleset: s.base_ruleset,
            start_era: s.start_era,
            future_era: s.future_era,
            turn_structure: s.turn_structure,
            moon_deposits: s.moon_deposits.into(),
            map_script: s.map_script,
            leader_pool: s.leader_pool.available_or_default(),
            map_poles: s.map_poles,
            game_speed,
            max_turns: s.max_turns,
            turn: s.turn,
            current: s.current,
            winner: s.winner,
            victory_type: s.victory_type,
            decided: s.decided,
            victory_conditions: s.victory_conditions,
            mercy_rule: s.mercy_rule,
            mercy_lanes: s.mercy_lanes,
            required_victory_types: s.required_victory_types,
            tactics: s.tactics,
            arena_flags: s.arena_flags.into(),
            victories_won: s.victories_won.into(),
            next_id: s.next_id,
            map: s.map,
            players: s.players.into(),
            units: s.units.into_iter().map(|u| (u.id, u)).collect(),
            spies: s.spies.into_iter().map(|spy| (spy.id, spy)).collect(),
            cities: s.cities.into_iter().map(|c| (c.id, c)).collect(),
            at_war: s.at_war.into_iter().collect(),
            peace_treaties: s.peace_treaties.into_iter().collect(),
            wars: s.wars.into_iter().collect(),
            chronicle: Chronicle {
                events: s.events.into(),
                siege: SiegeCensus::default(),
                disasters: DisasterCensus::default(),
                concluded_wars: Arc::new(s.concluded_wars),
                nuclear_strikes: Arc::new(s.nuclear_strikes),
                turn_stats: Arc::new(s.turn_stats),
                unit_move_trails: Arc::new(UnitMoveTrails::from_vec(s.unit_move_trails)),
            },
            barb_pid: s.barb_pid,
            barb_camps: s.barb_camps.into_iter().collect(),
            barb_naval_camps: s.barb_naval_camps.into_iter().collect(),
            barb_camp_guards: s.barb_camp_guards.into_iter().collect(),
            barb_scout_homes: s.barb_scout_homes.into(),
            barb_raider_homes: s.barb_raider_homes.into(),
            barb_scout_targets: s.barb_scout_targets.into(),
            barb_camp_targets: s.barb_camp_targets.into_iter().collect(),
            barb_alerted_until: s.barb_alerted_until.into_iter().collect(),
            barb_raid_stages: s.barb_raid_stages.into_iter().collect(),
            barb_boldness: s.barb_boldness.into_iter().collect(),
            barb_next_recruit: s.barb_next_recruit.into_iter().collect(),
            barb_camp_sites: s.barb_camp_sites.into_iter().collect(),
            routes: s.routes,
            world_era: s.world_era,
            world_era_since: s.world_era_since,
            world_era_countdown_end: s.world_era_countdown_end,
            climate_phase: s.climate_phase,
            forest_at_start: s.forest_at_start,
            deforestation_points: s.deforestation_points,
            deforestation_turns: s.deforestation_turns,
            meteor_strikes: s.meteor_strikes,
            disaster_intensity: s.disaster_intensity,
            disaster_frequency: s.disaster_frequency,
            game_modes: s.game_modes.into(),
            storms: s.storms,
            droughts: s.droughts,
            fires: s.fires,
            black_swans: s.black_swans,
            retired_great_people: s.retired_great_people.into(),
            great_person_offer_costs: s.great_person_offer_costs.into(),
            pending_deals: s.pending_deals,
            active_trade_deals: s.active_trade_deals,
            next_deal_id: s.next_deal_id,
            congress: s.congress,
            next_regular_congress: s.next_regular_congress,
            active_congress_effects: s.active_congress_effects,
            competition: s.competition,
            aid_requests: s.aid_requests,
            competition_lockout_until: s.competition_lockout_until.into(),
            native_competitions: s.native_competitions,
            last_special_session: s.last_special_session,
            pending_emergencies: s.pending_emergencies,
            active_emergencies: s.active_emergencies,
            occ: pos_map::UnitIndex::default(),
            city_by_pos: pos_map::CityIndex::default(),
            log: crate::actionlog::ActionLog::new(),
            host: Arc::new(HostMirror {
                observed_military_power: Arc::new(s.observed_military_power),
                host_unit_facts: Arc::new(s.host_unit_facts),
                host_inbound_spy_posts: Arc::new(s.host_inbound_spy_posts),
                host_maintenance: Arc::new(s.host_maintenance),
                observed_score: Arc::new(s.observed_score),
                observed_rival_wars: Arc::new(s.observed_rival_wars),
                observed_person_rivals: Arc::new(s.observed_person_rivals),
                observed_rival_cards: Arc::new(s.observed_rival_cards),
                observed_fellow_seats: Arc::new(s.observed_fellow_seats),
                observed_city_palaces: Arc::new(s.observed_city_palaces),
                observed_city_religion_markers: Arc::new(s.observed_city_religion_markers),
                observed_city_faiths: Arc::new(s.observed_city_faiths),
                observed_strategic_income_adjustments: Arc::new(
                    s.observed_strategic_income_adjustments,
                ),
                observed_trade_capacity: Arc::new(s.observed_trade_capacity),
                observed_spy_capacity: s.observed_spy_capacity,
                observed_leader_types: Arc::new(s.observed_leader_types),
                observed_yield_adjustments: Arc::new(s.observed_yield_adjustments),
                observed_public_empire_stats: Arc::new(s.observed_public_empire_stats),
                unseen_city_owners: s.unseen_city_owners,
                observed_majority_religion: Arc::new(s.observed_majority_religion),
                observed_visiting_tourists: Arc::new(
                    s.observed_visiting_tourists.into_iter().collect(),
                ),
                observed_city_yield_adjustments: Arc::new(s.observed_city_yield_adjustments),
                observed_city_amenity_adjustments: Arc::new(s.observed_city_amenity_adjustments),
                observed_city_housing_adjustments: Arc::new(s.observed_city_housing_adjustments),
                observed_tile_yield_adjustments: Arc::new(
                    s.observed_tile_yield_adjustments.into_iter().collect(),
                ),
                observed_route_posts: Arc::new(s.observed_route_posts.into_iter().collect()),
                great_commanders: Arc::new(s.great_commanders),
                observed_great_work_housing: s.observed_great_work_housing.map(Arc::new),
                observed_route_yields: Arc::new(s.observed_route_yields.into_iter().collect()),
                observed_incoming_route_deltas: Arc::new(s.observed_incoming_route_deltas),
                observed_route_options: Arc::new(s.observed_route_options.into_iter().collect()),
                observed_appeal: Arc::new(s.observed_appeal.into_iter().collect()),
                observed_fresh_water: Arc::new(s.observed_fresh_water.into_iter().collect()),
                observed_tourism_per_turn: Arc::new(
                    s.observed_tourism_per_turn.into_iter().collect(),
                ),
                observed_climate: s.observed_climate,
                observed_city_worked_tiles: Arc::new(s.observed_city_worked_tiles),
                observed_city_specialists: Arc::new(s.observed_city_specialists),
                observed_city_loyalty_per_turn: Arc::new(s.observed_city_loyalty_per_turn),
                observed_settlement_loyalty: s.observed_settlement_loyalty.map(Arc::new),
                observed_city_strength: Arc::new(s.observed_city_strength),
                observed_city_ranged_strength: Arc::new(s.observed_city_ranged_strength),
                observed_city_max_wall_hp: Arc::new(s.observed_city_max_wall_hp),
                observed_wall_tier_rules: false,
                lump_quote_viewer: None,
                observed_builders_avoid_mountains: false,
                congress_host_joiners: BTreeSet::new(),
                // Not carried in a save: host refusals are rebuilt from the run's event
                // log on every reconstruction, so a stale copy would only mislead.
                blocked_city_sites: Arc::new(BTreeSet::new()),
                host_observed: Arc::new(BTreeSet::new()),
                rivals_play_rhai_5: false,
                observed_foreign_spaceport_parents: Arc::new(BTreeMap::new()),
                host_visible_spaceport_foundations: Arc::new(BTreeSet::new()),
                closed_borders: BTreeSet::new(),
                unseen_major_borders: BTreeSet::new(),
                sealed_border_owners: BTreeMap::new(),
                rock_band_barred_hosts: BTreeSet::new(),
                blocked_improvement_sites: Arc::new(BTreeSet::new()),
                blocked_improvements: Arc::new(BTreeMap::new()),
                great_person_plots: BTreeMap::new(),
                blocked_promotions: Arc::new(BTreeMap::new()),
                host_band_promotions: Arc::new(BTreeMap::new()),
                blocked_strikes: Arc::new(BTreeSet::new()),
                host_war_blocks: Arc::new(BTreeSet::new()),
                host_war_type_permissions: Arc::new(BTreeMap::new()),
                host_envoy_permissions: Arc::new(BTreeMap::new()),
                host_levy_quotes: Arc::new(BTreeMap::new()),
                host_previews: Arc::new(BTreeMap::new()),
                blocked_trade_routes: Arc::new(BTreeSet::new()),
                blocked_policies: Arc::new(BTreeSet::new()),
                host_policy_choices: BTreeMap::new(),
                host_policy_windows: BTreeMap::new(),
                blocked_pantheons: Arc::new(BTreeSet::new()),
                blocked_districts: Arc::new(BTreeMap::new()),
                host_district_sites: Arc::new(BTreeMap::new()),
                host_wonder_sites: Arc::new(BTreeMap::new()),
                blocked_wonders: Arc::new(BTreeMap::new()),
                host_unavailable_wonders: Arc::new(BTreeSet::new()),
                blocked_production: Arc::new(BTreeMap::new()),
                blocked_purchases: Arc::new(BTreeMap::new()),
                host_buildable: Arc::new(BTreeMap::new()),
                host_laser_power_shortfalls: BTreeSet::new(),
                host_saved_work: Arc::new(BTreeMap::new()),
                host_research_quotes: Arc::new(BTreeMap::new()),
                host_research_base_rules: None,
                host_revealed_research: Arc::new(BTreeSet::new()),
                host_research_eligibility: Arc::new(BTreeMap::new()),
                host_unit_resource_prices: Arc::new(BTreeMap::new()),
                host_purchasable: Arc::new(BTreeMap::new()),
                host_plot_purchases: Arc::new(BTreeMap::new()),
                host_district_plots: Arc::new(BTreeMap::new()),
                host_district_capacity: Arc::new(BTreeMap::new()),
                host_competitions: Arc::new(s.host_competitions),
                host_gate: None,
            }),
        };
        g.set_host_research_prerequisites(s.host_research_prerequisites)
            .unwrap_or_else(|error| panic!("invalid saved native research prerequisites: {error}"));
        // Saves from before the two-stage Loyalty model have no Free Cities
        // seat. Appending it preserves every existing player id.
        g.ensure_free_city_player();
        for u in g.units.values() {
            g.occ.push(&g.map.tiles, u.pos, u.id);
        }
        for c in g.cities.values() {
            g.city_by_pos.insert(&g.map.tiles, c.pos, c.id);
        }
        let legacy: Vec<u32> = g
            .cities
            .values()
            .filter(|c| c.wall_hp < 0)
            .map(|c| c.id)
            .collect();
        for cid in legacy {
            let max = g.city_max_wall_hp(&g.cities[&cid]);
            g.cities.get_mut(&cid).unwrap().wall_hp = max;
        }
        let legacy_encampments: Vec<u32> = g
            .cities
            .values()
            .filter(|c| g.city_has_district_family(c, crate::name!("encampment")))
            .map(|c| c.id)
            .collect();
        for cid in legacy_encampments {
            let max = g.city_max_wall_hp(&g.cities[&cid]);
            let city = g.cities.get_mut(&cid).unwrap();
            if city.encampment_hp <= 0 && !city.encampment_pillaged {
                city.encampment_hp = 100;
            }
            if city.encampment_wall_hp < 0 {
                city.encampment_wall_hp = max;
            }
        }
        for cid in g.cities.keys().copied().collect::<Vec<_>>() {
            g.restore_other_defending_districts(cid);
        }
        let unit_ids: Vec<u32> = g.units.keys().copied().collect();
        for uid in unit_ids {
            let max_attacks = g.unit_max_attacks(uid);
            let unit = g.units.get_mut(&uid).unwrap();
            // Missing legacy fields already deserialize through `one_attack`.
            // Preserve a real mid-turn zero so save/load cannot restore an
            // attack that the unit has already spent.
            unit.attacks_left = unit.attacks_left.clamp(0, max_attacks);
            if unit.religion.is_none() && g.rules.units[unit.kind].class == "religious" {
                unit.religion = g.players[unit.owner].religion.clone();
            }
        }
        let governor_ids: Vec<Name> = g.rules.governors.keys().cloned().collect();
        for player in g.players.iter_mut() {
            // Favor lived in the generic counter map in pre-trade saves.
            // Migrate it once into the typed balance used by Congress and
            // diplomatic trades without changing the save format version.
            // Only a save with no favor field qualifies: the engine still adds
            // every grant to `counters["diplomatic_favor"]`, so it is a
            // lifetime total, and treating a spent balance of exactly zero as
            // "never migrated" handed a seat back everything it had ever
            // earned (seen by the core-state probe, #5749).
            if player.diplomatic_favor.is_nan() {
                player.diplomatic_favor = player
                    .counters
                    .get("diplomatic_favor")
                    .copied()
                    .unwrap_or(0)
                    .max(0) as f64;
            }
            if player.governor_roster.is_empty() && !player.governors.is_empty() {
                for (governor, city) in governor_ids.iter().zip(player.governors.iter().copied()) {
                    player.governor_roster.insert(
                        governor.to_string(),
                        GovernorState {
                            city: Some(city),
                            assigned_turn: 0,
                            disabled_until: 0,
                            promotions: BTreeSet::new(),
                        },
                    );
                }
                player.governor_titles_spent = player.governor_roster.len();
            }
        }
        g.refresh_great_person_offers();
        if needs_visibility_backfill {
            // Legacy saves know which tiles were explored but predate
            // last-seen snapshots. Seed those once from the loaded world.
            g.backfill_visibility_memory();
            g.refresh_all_visibility();
        }
        g.repair_legacy_war_log();
        g
    }
}

impl From<Game> for GameSer {
    fn from(g: Game) -> GameSer {
        let host_research_prerequisites = g.host_research_prerequisites();
        let future_tree_layout = g
            .host_research_base_rules
            .as_ref()
            .unwrap_or(&g.rules)
            .future_tree_layout();
        let host = Arc::unwrap_or_clone(g.host);
        GameSer {
            seed: g.seed,
            future_tree_layout: Some(future_tree_layout),
            host_research_prerequisites,
            visibility_memory_version: 1,
            difficulty: g.difficulty,
            barbarian_difficulty: g.barbarian_difficulty,
            // `game_speed` is the live, typed setting used by every rules
            // calculation.  Keep the compatibility string in lockstep so a
            // save cannot preserve two conflicting speeds.
            speed: g.game_speed.id().to_string(),
            human_seats: g.human_seats,
            handicap_exempt: g.handicap_exempt,
            seat_cheat_levels: g.seat_cheat_levels,
            ai_yield_rung: g.ai_yield_rung,
            ai_space_project_cost_pct: g.ai_space_project_cost_pct,
            ai_late_science_pct: g.ai_late_science_pct,
            ai_yield_curve: g.ai_yield_curve,
            ai_space_tech_floor: g.ai_space_tech_floor,
            ai_luxury_sale_pct: g.ai_luxury_sale_pct,
            ai_leaves_the_statue: g.ai_leaves_the_statue,
            ai_statue_opens: g.ai_statue_opens,
            ai_contests_diplomacy: g.ai_contests_diplomacy,
            ai_theological_attack_pct: g.ai_theological_attack_pct,
            mods: g.mods,
            events: g.chronicle.events.into(),
            base_ruleset: g.base_ruleset,
            start_era: g.start_era,
            future_era: g.future_era,
            turn_structure: g.turn_structure,
            moon_deposits: g.moon_deposits.into_inner(),
            map_script: g.map_script,
            leader_pool: g.leader_pool,
            map_poles: g.map_poles,
            game_speed: g.game_speed,
            max_turns: g.max_turns,
            turn: g.turn,
            current: g.current,
            winner: g.winner,
            victory_type: g.victory_type,
            decided: g.decided,
            victory_conditions: g.victory_conditions,
            mercy_rule: g.mercy_rule,
            mercy_lanes: g.mercy_lanes,
            required_victory_types: g.required_victory_types,
            tactics: g.tactics,
            arena_flags: g.arena_flags.into_inner(),
            victories_won: g.victories_won.into_inner(),
            next_id: g.next_id,
            rng: g.rng,
            at_war: g.at_war.into_iter().collect(),
            observed_military_power: Arc::unwrap_or_clone(host.observed_military_power),
            host_unit_facts: Arc::unwrap_or_clone(host.host_unit_facts),
            host_inbound_spy_posts: Arc::unwrap_or_clone(host.host_inbound_spy_posts),
            host_maintenance: Arc::unwrap_or_clone(host.host_maintenance),
            observed_score: Arc::unwrap_or_clone(host.observed_score),
            observed_rival_wars: Arc::unwrap_or_clone(host.observed_rival_wars),
            observed_person_rivals: Arc::unwrap_or_clone(host.observed_person_rivals),
            observed_rival_cards: Arc::unwrap_or_clone(host.observed_rival_cards),
            observed_fellow_seats: Arc::unwrap_or_clone(host.observed_fellow_seats),
            observed_city_palaces: Arc::unwrap_or_clone(host.observed_city_palaces),
            observed_city_religion_markers: Arc::unwrap_or_clone(
                host.observed_city_religion_markers,
            ),
            observed_city_faiths: Arc::unwrap_or_clone(host.observed_city_faiths),
            observed_strategic_income_adjustments: Arc::unwrap_or_clone(
                host.observed_strategic_income_adjustments,
            ),
            observed_trade_capacity: Arc::unwrap_or_clone(host.observed_trade_capacity),
            observed_spy_capacity: host.observed_spy_capacity,
            observed_leader_types: Arc::unwrap_or_clone(host.observed_leader_types),
            observed_yield_adjustments: Arc::unwrap_or_clone(host.observed_yield_adjustments),
            observed_public_empire_stats: Arc::unwrap_or_clone(host.observed_public_empire_stats),
            unseen_city_owners: host.unseen_city_owners,
            observed_majority_religion: Arc::unwrap_or_clone(host.observed_majority_religion),
            observed_visiting_tourists: Arc::unwrap_or_clone(host.observed_visiting_tourists)
                .into_iter()
                .collect(),
            observed_city_yield_adjustments: Arc::unwrap_or_clone(
                host.observed_city_yield_adjustments,
            ),
            observed_city_amenity_adjustments: Arc::unwrap_or_clone(
                host.observed_city_amenity_adjustments,
            ),
            observed_city_housing_adjustments: Arc::unwrap_or_clone(
                host.observed_city_housing_adjustments,
            ),
            observed_tile_yield_adjustments: Arc::unwrap_or_clone(
                host.observed_tile_yield_adjustments,
            )
            .into_iter()
            .collect(),
            great_commanders: Arc::unwrap_or_clone(host.great_commanders),
            observed_route_posts: Arc::unwrap_or_clone(host.observed_route_posts)
                .into_iter()
                .collect(),
            observed_great_work_housing: host.observed_great_work_housing.map(Arc::unwrap_or_clone),
            observed_route_yields: Arc::unwrap_or_clone(host.observed_route_yields)
                .into_iter()
                .collect(),
            observed_incoming_route_deltas: Arc::unwrap_or_clone(
                host.observed_incoming_route_deltas,
            ),
            observed_route_options: Arc::unwrap_or_clone(host.observed_route_options)
                .into_iter()
                .collect(),
            observed_appeal: Arc::unwrap_or_clone(host.observed_appeal)
                .into_iter()
                .collect(),
            observed_fresh_water: Arc::unwrap_or_clone(host.observed_fresh_water)
                .into_iter()
                .collect(),
            observed_tourism_per_turn: Arc::unwrap_or_clone(host.observed_tourism_per_turn)
                .into_iter()
                .collect(),
            observed_climate: host.observed_climate,
            observed_city_worked_tiles: Arc::unwrap_or_clone(host.observed_city_worked_tiles),
            observed_city_specialists: Arc::unwrap_or_clone(host.observed_city_specialists),
            observed_city_loyalty_per_turn: Arc::unwrap_or_clone(
                host.observed_city_loyalty_per_turn,
            ),
            observed_settlement_loyalty: host.observed_settlement_loyalty.map(Arc::unwrap_or_clone),
            observed_city_strength: Arc::unwrap_or_clone(host.observed_city_strength),
            observed_city_ranged_strength: Arc::unwrap_or_clone(host.observed_city_ranged_strength),
            observed_city_max_wall_hp: Arc::unwrap_or_clone(host.observed_city_max_wall_hp),
            peace_treaties: g.peace_treaties.into_iter().collect(),
            wars: g.wars.into_iter().collect(),
            concluded_wars: Arc::unwrap_or_clone(g.chronicle.concluded_wars),
            nuclear_strikes: Arc::unwrap_or_clone(g.chronicle.nuclear_strikes),
            turn_stats: Arc::unwrap_or_clone(g.chronicle.turn_stats),
            unit_move_trails: Arc::unwrap_or_clone(g.chronicle.unit_move_trails).into_vec(),
            barb_pid: g.barb_pid,
            barb_camps: g.barb_camps.into_iter().collect(),
            barb_naval_camps: g.barb_naval_camps.into_iter().collect(),
            barb_camp_guards: g.barb_camp_guards.into_iter().collect(),
            barb_scout_homes: g.barb_scout_homes.into_inner(),
            barb_raider_homes: g.barb_raider_homes.into_inner(),
            barb_scout_targets: g.barb_scout_targets.into_inner(),
            barb_camp_targets: g.barb_camp_targets.into_iter().collect(),
            barb_alerted_until: g.barb_alerted_until.into_iter().collect(),
            barb_raid_stages: g.barb_raid_stages.into_iter().collect(),
            barb_boldness: g.barb_boldness.into_iter().collect(),
            barb_next_recruit: g.barb_next_recruit.into_iter().collect(),
            barb_camp_sites: g.barb_camp_sites.into_iter().collect(),
            routes: g.routes,
            world_era: g.world_era,
            world_era_since: g.world_era_since,
            world_era_countdown_end: g.world_era_countdown_end,
            climate_phase: g.climate_phase,
            forest_at_start: g.forest_at_start,
            deforestation_points: g.deforestation_points,
            deforestation_turns: g.deforestation_turns,
            meteor_strikes: g.meteor_strikes,
            disaster_intensity: g.disaster_intensity,
            disaster_frequency: g.disaster_frequency,
            game_modes: g.game_modes.into_inner(),
            storms: g.storms,
            droughts: g.droughts,
            fires: g.fires,
            black_swans: g.black_swans,
            retired_great_people: g.retired_great_people.into_inner(),
            great_person_offer_costs: g.great_person_offer_costs.into_inner(),
            pending_deals: g.pending_deals,
            active_trade_deals: g.active_trade_deals,
            next_deal_id: g.next_deal_id,
            congress: g.congress,
            next_regular_congress: g.next_regular_congress,
            active_congress_effects: g.active_congress_effects,
            host_competitions: Arc::unwrap_or_clone(host.host_competitions),
            competition: g.competition,
            aid_requests: g.aid_requests,
            competition_lockout_until: g.competition_lockout_until.into_inner(),
            native_competitions: g.native_competitions,
            last_special_session: g.last_special_session,
            pending_emergencies: g.pending_emergencies,
            active_emergencies: g.active_emergencies,
            map: g.map,
            players: g.players.into(),
            units: g.units.into_values().collect(),
            spies: g.spies.into_inner().into_values().collect(),
            cities: g.cities.into_values().collect(),
        }
    }
}

/// What a one-hex step onto a tile is allowed to do.
///
/// Civilization VI checks the stacking layer at the **end** of a move, not at
/// every step, so "may this unit enter that hex" and "may this unit finish
/// there" are two different questions and only the second one asks about a
/// friendly unit standing in the way. See [`Game::entry_at`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    /// The step is illegal: terrain, a cliff, a border, a hostile city or a
    /// foreign unit. Nothing about waiting or spending more Movement helps.
    Blocked,
    /// The unit may cross this tile but may not end its movement on it,
    /// because one of its own units already holds the same stacking layer.
    Pass,
    /// The unit may cross this tile and may end its movement on it.
    Stop,
}

impl Game {
    /// Remove the generated settlements before a foreign authoritative board is
    /// planted. Map generation seats city-states immediately; a mirror needs their
    /// player slots but must not retain their invented cities or borders.
    pub(crate) fn clear_mirror_cities(&mut self) {
        self.invalidate_routing_paths();
        self.cities.clear();
        self.city_by_pos.clear();
        self.routes.clear();
        Arc::make_mut(&mut self.observed_city_loyalty_per_turn).clear();
        self.observed_settlement_loyalty = None;
        Arc::make_mut(&mut self.observed_city_strength).clear();
        Arc::make_mut(&mut self.observed_city_ranged_strength).clear();
        Arc::make_mut(&mut self.observed_city_palaces).clear();
        Arc::make_mut(&mut self.observed_city_religion_markers).clear();
        Arc::make_mut(&mut self.observed_city_faiths).clear();
        Arc::make_mut(&mut self.observed_city_max_wall_hp).clear();
        Arc::make_mut(&mut self.observed_city_yield_adjustments).clear();
        Arc::make_mut(&mut self.observed_city_amenity_adjustments).clear();
        Arc::make_mut(&mut self.observed_city_housing_adjustments).clear();
        Arc::make_mut(&mut self.observed_tile_yield_adjustments).clear();
        Arc::make_mut(&mut self.observed_route_posts).clear();
        self.observed_great_work_housing = None;
        Arc::make_mut(&mut self.observed_route_yields).clear();
        Arc::make_mut(&mut self.observed_incoming_route_deltas).clear();
        Arc::make_mut(&mut self.observed_route_options).clear();
        Arc::make_mut(&mut self.observed_city_worked_tiles).clear();
        Arc::make_mut(&mut self.observed_city_specialists).clear();
        for tile in self.map.tiles.values_mut() {
            tile.owner_city = None;
            let had_infrastructure = tile.district.is_some()
                || tile.district_foundation.is_some()
                || tile.wonder.is_some();
            tile.district = None;
            tile.district_foundation = None;
            tile.wonder = None;
            if had_infrastructure {
                tile.pillaged = false;
            }
        }
        for player in self.players.iter_mut() {
            player.remembered_cities.clear();
            player.city_directives.clear();
            player.citizen_locks.clear();
            player.specialist_locks.clear();
            player.citizen_focus.clear();
        }
    }

    /// Reconcile an authoritative external city roster without firing conquest
    /// rewards, grievances, population loss, or any other simulated transition.
    pub(crate) fn mirror_set_city_owner(&mut self, cid: u32, owner: usize) {
        let changed = self
            .cities
            .get(&cid)
            .is_some_and(|city| city.owner != owner);
        if let Some(city) = self.cities.get_mut(&cid) {
            city.owner = owner;
        }
        if changed {
            self.invalidate_routing_paths();
        }
    }

    /// Remove a city that the authoritative mirror says this seat no longer owns.
    /// A later observed owner can place it again in the same synchronization pass.
    pub(crate) fn mirror_remove_city(&mut self, cid: u32) {
        let Some(city) = self.cities.remove(&cid) else {
            return;
        };
        self.invalidate_routing_paths();
        let mut infrastructure: BTreeSet<Pos> = city
            .districts
            .iter()
            .map(|(_, position)| *position)
            .chain(city.wonders.values().copied())
            .collect();
        infrastructure.extend(city.queue.iter().filter_map(|item| match item {
            Item::District { pos, .. } | Item::Wonder { pos, .. } => Some(*pos),
            _ => None,
        }));
        self.city_by_pos.remove(&self.map.tiles, city.pos);
        for tile in self.map.tiles.values_mut() {
            if tile.owner_city == Some(cid) {
                tile.owner_city = None;
            }
        }
        for position in infrastructure {
            if let Some(tile) = self.map.tiles.get_mut(&position) {
                tile.district = None;
                tile.district_foundation = None;
                tile.wonder = None;
                tile.pillaged = false;
            }
        }
        Arc::make_mut(&mut self.observed_city_loyalty_per_turn).remove(&cid);
        Arc::make_mut(&mut self.observed_city_strength).remove(&cid);
        Arc::make_mut(&mut self.observed_city_ranged_strength).remove(&cid);
        Arc::make_mut(&mut self.observed_city_palaces).remove(&cid);
        Arc::make_mut(&mut self.observed_city_religion_markers).remove(&cid);
        Arc::make_mut(&mut self.observed_city_faiths).remove(&cid);
        Arc::make_mut(&mut self.observed_city_max_wall_hp).remove(&cid);
        Arc::make_mut(&mut self.observed_city_yield_adjustments).remove(&cid);
        Arc::make_mut(&mut self.observed_city_amenity_adjustments).remove(&cid);
        Arc::make_mut(&mut self.observed_city_housing_adjustments).remove(&cid);
        Arc::make_mut(&mut self.observed_city_worked_tiles).remove(&cid);
        Arc::make_mut(&mut self.observed_city_specialists).remove(&cid);
        for player in self.players.iter_mut() {
            player.city_directives.remove(&cid);
            player.citizen_locks.remove(&cid);
            player.specialist_locks.remove(&cid);
            player.citizen_focus.remove(&cid);
        }
    }

    /// Copy a constructor template for a newly observed Native board.
    /// Normal speculative clones share reach answers for the same board;
    /// a fresh reconstruction must leave its template's read cache untouched.
    pub(crate) fn clone_for_native_rebuild(&self) -> Self {
        let mut game = self.clone();
        game.attack_reach_cache = Arc::new(std::sync::Mutex::new(AttackReachCache::default()));
        game
    }

    pub fn new(
        num_players: usize,
        width: i32,
        height: i32,
        seed: u64,
        max_turns: u32,
        num_city_states: usize,
    ) -> Game {
        Game::new_full(
            num_players,
            width,
            height,
            seed,
            max_turns,
            num_city_states,
            true,
        )
    }

    pub fn new_full(
        num_players: usize,
        width: i32,
        height: i32,
        seed: u64,
        max_turns: u32,
        num_city_states: usize,
        barbarians: bool,
    ) -> Game {
        Game::new_with(GameOptions {
            barbarians,
            ..GameOptions::new(num_players, width, height, seed, max_turns, num_city_states)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_with_setup(
        num_players: usize,
        width: i32,
        height: i32,
        seed: u64,
        max_turns: u32,
        num_city_states: usize,
        map_script: MapScript,
        game_speed: GameSpeed,
        barbarians: bool,
    ) -> Game {
        Game::new_with(GameOptions {
            barbarians,
            map_script,
            speed: game_speed.id().to_string(),
            ..GameOptions::new(num_players, width, height, seed, max_turns, num_city_states)
        })
    }

    /// The one real constructor. Everything the setup screen can choose lives
    /// in [`GameOptions`]; the older positional constructors delegate here.
    pub fn new_with(options: GameOptions) -> Game {
        let GameOptions {
            players: num_players,
            width,
            height,
            seed,
            max_turns,
            city_states: num_city_states,
            barbarians,
            base_ruleset,
            start_era,
            future_era,
            map_script,
            map_topology,
            map_poles,
            difficulty,
            barbarian_difficulty,
            speed,
            human_seats,
            handicap_exempt,
            seat_cheat_levels,
            ai_yield_rung,
            ai_space_project_cost_pct,
            ai_late_science_pct,
            ai_yield_curve,
            ai_space_tech_floor,
            ai_luxury_sale_pct,
            ai_leaves_the_statue,
            ai_statue_opens,
            ai_contests_diplomacy,
            ai_theological_attack_pct,
            teams,
            disaster_intensity,
            game_modes,
            civs,
            leader_pool,
            randomize_civs,
            turn_structure,
            mercy_rule,
            required_victory_types,
            victory_conditions,
            tactics,
        } = options;
        // Only an arena is handed an economy, and only a sane one. A scenario
        // is handed the one its battle was fought under, whatever was asked
        // for — see `TacticsRules::for_script`.
        let tactics = tactics.for_script(map_script);
        // An arena keeps a battle's clock, not a civilization's. Five hundred
        // turns is the length of a history; a battle on a ten-hex field should
        // end much sooner. The selected deadline is a backstop rather than the
        // usual ending: most battles reach the last army standing first, and
        // one where both sides survive the clock is a draw.

        // A rung past the end of the ladder is clamped rather than fatal: a
        // client from a later build must not be able to construct a world that
        // reads as a later era than the rules have a tree for.
        let start_era = start_era.min(crate::setup::last_start_era());
        // A custom arena's era is the arena's own setting: one rung, a fresh
        // roll per battle, or a pool's latest — see `TacticsEra`. A named
        // scenario keeps the era its battle was fought in, and every other
        // world keeps the start era it was asked for.
        let start_era = if map_script.is_battlefield() && !map_script.is_scenario() {
            tactics.era.start_era(start_era, seed)
        } else {
            start_era
        };
        assert!(
            teams.is_empty() || teams.len() == num_players,
            "team assignments must be empty or contain one entry per major player"
        );
        let leader_pool = leader_pool.available_or_default();
        let mut rules = Rules::for_game(seed, None, future_era);
        assert!(
            rules.difficulties.contains_key(&difficulty),
            "unknown difficulty {difficulty}"
        );
        assert!(
            rules.difficulties.contains_key(&barbarian_difficulty),
            "unknown barbarian difficulty {barbarian_difficulty}"
        );
        assert!(
            rules.speeds.contains_key(&speed),
            "unknown game speed {speed}"
        );
        // A level past the top of the scale plays the top, and a seat that is
        // no major of this game is dropped, rather than either being fatal:
        // the map arrives from command lines and lobby requests alike.
        let top_cheat_level = rules.top_cheat_level();
        let seat_cheat_levels: BTreeMap<usize, usize> = seat_cheat_levels
            .into_iter()
            .filter(|(seat, _)| *seat < num_players)
            .map(|(seat, level)| (seat, level.min(top_cheat_level)))
            .collect();
        let mut known_civs = rules.civs.keys().cloned().collect::<BTreeSet<_>>();
        known_civs.extend(
            leader_roster::all()
                .iter()
                .filter(|record| record.available)
                .map(|record| Name::new(&record.civ)),
        );
        // A scenario names both sides. Its seats are the two fleets rather
        // than two civilizations picked from a pool, and seat 0 is the side
        // that historically moved first, so neither the lobby's roster nor a
        // randomizer gets a say — a Trafalgar fought by Nubia and Scythia
        // would be a map with a misleading name on it.
        let seated = match map_script.scenario_civs().filter(|_| num_players == 2) {
            Some(sides) => sides.iter().map(|civ| (*civ).to_string()).collect(),
            None if randomize_civs => {
                let mut roster_rng = Rng::new(seed ^ 0x4349_5656_4953_4349);
                seat_civs_randomized(
                    num_players,
                    &civs,
                    &known_civs,
                    leader_pool,
                    &mut roster_rng,
                )
            }
            None => seat_civs(num_players, &civs, &known_civs, leader_pool),
        };
        if seated
            .iter()
            .any(|civ| !leader_roster::uses_civ6_mechanics(civ))
        {
            leader_roster::install_neutral_identities(Arc::make_mut(&mut rules), &seated);
        }
        let leader_starts: Vec<_> = seated
            .iter()
            .map(|civ| {
                leader_roster::true_start(civ)
                    .unwrap_or_else(|| panic!("selected leader {civ:?} has no true-start point"))
            })
            .collect();
        // Which city-states this world seats, decided before the map so their
        // own sites can steer where they land on a true-start Earth. Its own
        // stream, like the civilization draw above: a world's city-states
        // changing must not shift a single number the generator rolls, or
        // every existing seed would generate a different map.
        let mut minor_rng = Rng::new(seed ^ 0x4d49_4e4f_5253_4954);
        let city_state_seats = crate::city_states::seat_selection(
            &rules.city_states.roster,
            num_city_states,
            &mut minor_rng,
        );
        let minor_starts: Vec<_> = city_state_seats
            .iter()
            .map(|index| rules.city_states.roster[*index].site())
            .collect();
        let mut rng = Rng::new(seed);
        let map_size = MapSize::from_dimensions(width, height)
            .unwrap_or_else(|| MapSize::for_players(num_players));
        let (map, spawns) = mapgen::generate_with_script_and_leader_starts(
            &rules,
            width,
            height,
            num_players,
            num_city_states,
            map_size.natural_wonders,
            map_size.continents,
            map_script,
            map_topology,
            map_poles,
            &leader_starts,
            &minor_starts,
            &mut rng,
        );
        // After the world, deliberately: a ruleset with nothing on the Moon
        // draws no numbers here, so a classic game rolls exactly the map it
        // always did from a given seed.
        let moon_deposits = Self::roll_moon_deposits(&rules, &mut rng);
        let game_speed = GameSpeed::from_id(&speed).unwrap_or(GameSpeed::Standard);
        let mut g = Game {
            rules,
            vision: std::cell::RefCell::new(VisionCache::default()),
            vision_frames: VisionFrameCache::default(),
            routing: std::cell::RefCell::new(RoutingCache::default()),
            route_scratch: std::cell::RefCell::new(RouteScratch::default()),
            query_memo: QueryCache::default(),
            view_rules: Default::default(),
            attack_reach_cache: Arc::new(std::sync::Mutex::new(AttackReachCache::default())),
            remembered_under: SharedVec::default(),
            track_fog_memory: true,
            track_war_ledger: true,
            planning_role: PlanningRole::Off,
            observed_by: None,
            concert_halls: BTreeMap::new(),
            client_luxuries: None,
            deal_quotes: None,
            treaty_terms: None,
            visibility_batch: VisibilityBatch::default(),
            visibility_suppressed: false,
            rng,
            seed,
            difficulty,
            barbarian_difficulty,
            speed,
            human_seats,
            handicap_exempt,
            seat_cheat_levels,
            ai_yield_rung,
            ai_space_project_cost_pct,
            ai_late_science_pct,
            ai_yield_curve,
            ai_space_tech_floor,
            ai_luxury_sale_pct,
            ai_leaves_the_statue,
            ai_statue_opens,
            ai_contests_diplomacy,
            ai_theological_attack_pct,
            base_ruleset,
            start_era,
            future_era,
            turn_structure,
            moon_deposits: moon_deposits.into(),
            map_script,
            leader_pool,
            map_poles,
            game_speed,
            mods: crate::mods::active_names(),
            max_turns,
            turn: 1,
            current: 0,
            winner: None,
            victory_type: None,
            decided: None,
            victory_conditions,
            mercy_rule,
            mercy_lanes: Vec::new(),
            required_victory_types,
            tactics,
            arena_flags: CowMap::new(),
            victories_won: CowMap::new(),
            next_id: 1,
            map,
            players: Players::default(),
            units: Units::default(),
            spies: CowMap::new(),
            cities: Cities::default(),
            at_war: BTreeSet::new(),
            peace_treaties: CowMap::new(),
            wars: CowMap::new(),
            chronicle: Chronicle::default(),
            barb_pid: None,
            barb_camps: CowMap::new(),
            barb_naval_camps: CowSet::new(),
            barb_camp_guards: CowMap::new(),
            barb_scout_homes: CowMap::new(),
            barb_raider_homes: CowMap::new(),
            barb_scout_targets: CowMap::new(),
            barb_camp_targets: CowMap::new(),
            barb_alerted_until: CowMap::new(),
            barb_raid_stages: CowMap::new(),
            barb_boldness: CowMap::new(),
            barb_next_recruit: CowMap::new(),
            barb_camp_sites: CowMap::new(),
            routes: Vec::new(),
            world_era: start_era,
            world_era_since: 0,
            world_era_countdown_end: None,
            climate_phase: 0,
            forest_at_start: 0,
            deforestation_points: 0,
            deforestation_turns: 0,
            meteor_strikes: 0,
            disaster_intensity,
            disaster_frequency: DEFAULT_DISASTER_FREQUENCY,
            game_modes: game_modes.into(),
            storms: Vec::new(),
            droughts: Vec::new(),
            fires: Vec::new(),
            black_swans: Vec::new(),
            retired_great_people: CowSet::new(),
            great_person_offer_costs: CowMap::new(),
            pending_deals: Vec::new(),
            active_trade_deals: Vec::new(),
            next_deal_id: 1,
            congress: None,
            next_regular_congress: None,
            active_congress_effects: Vec::new(),
            competition: None,
            aid_requests: Vec::new(),
            competition_lockout_until: CowMap::new(),
            native_competitions: true,
            last_special_session: 0,
            pending_emergencies: Vec::new(),
            active_emergencies: Vec::new(),
            occ: pos_map::UnitIndex::default(),
            city_by_pos: pos_map::CityIndex::default(),
            log: crate::actionlog::ActionLog::new(),
            host: Arc::new(HostMirror {
                observed_military_power: Arc::new(BTreeMap::new()),
                host_unit_facts: Arc::new(BTreeMap::new()),
                host_inbound_spy_posts: Arc::new(BTreeSet::new()),
                host_maintenance: Arc::new(BTreeMap::new()),
                observed_score: Arc::new(BTreeMap::new()),
                observed_rival_wars: Arc::new(BTreeSet::new()),
                observed_person_rivals: Arc::new(BTreeSet::new()),
                observed_rival_cards: Arc::new(BTreeSet::new()),
                observed_fellow_seats: Arc::new(BTreeSet::new()),
                observed_city_palaces: Arc::new(BTreeMap::new()),
                observed_city_religion_markers: Arc::new(BTreeSet::new()),
                observed_city_faiths: Arc::new(BTreeMap::new()),
                observed_strategic_income_adjustments: Arc::new(BTreeMap::new()),
                observed_trade_capacity: Arc::new(BTreeMap::new()),
                observed_spy_capacity: None,
                observed_leader_types: Arc::new(BTreeMap::new()),
                observed_yield_adjustments: Arc::new(BTreeMap::new()),
                observed_public_empire_stats: Arc::new(BTreeMap::new()),
                unseen_city_owners: BTreeSet::new(),
                observed_majority_religion: Arc::new(BTreeMap::new()),
                observed_visiting_tourists: Arc::new(BTreeMap::new()),
                observed_city_yield_adjustments: Arc::new(BTreeMap::new()),
                observed_city_amenity_adjustments: Arc::new(BTreeMap::new()),
                observed_city_housing_adjustments: Arc::new(BTreeMap::new()),
                observed_tile_yield_adjustments: Arc::new(BTreeMap::new()),
                observed_route_posts: Arc::new(BTreeMap::new()),
                great_commanders: Arc::new(Vec::new()),
                observed_great_work_housing: None.map(Arc::new),
                observed_route_yields: Arc::new(BTreeMap::new()),
                observed_incoming_route_deltas: Arc::new(BTreeMap::new()),
                observed_city_worked_tiles: Arc::new(BTreeMap::new()),
                observed_city_specialists: Arc::new(BTreeMap::new()),
                observed_city_loyalty_per_turn: Arc::new(BTreeMap::new()),
                observed_settlement_loyalty: None,
                observed_city_strength: Arc::new(BTreeMap::new()),
                observed_city_ranged_strength: Arc::new(BTreeMap::new()),
                observed_city_max_wall_hp: Arc::new(BTreeMap::new()),
                observed_wall_tier_rules: false,
                lump_quote_viewer: None,
                observed_builders_avoid_mountains: false,
                congress_host_joiners: BTreeSet::new(),
                blocked_city_sites: Arc::new(BTreeSet::new()),
                host_observed: Arc::new(BTreeSet::new()),
                rivals_play_rhai_5: false,
                observed_foreign_spaceport_parents: Arc::new(BTreeMap::new()),
                host_visible_spaceport_foundations: Arc::new(BTreeSet::new()),
                observed_appeal: Arc::new(BTreeMap::new()),
                observed_fresh_water: Arc::new(BTreeMap::new()),
                observed_tourism_per_turn: Arc::new(BTreeMap::new()),
                observed_route_options: Arc::new(BTreeMap::new()),
                observed_climate: None,
                closed_borders: BTreeSet::new(),
                unseen_major_borders: BTreeSet::new(),
                sealed_border_owners: BTreeMap::new(),
                rock_band_barred_hosts: BTreeSet::new(),
                blocked_improvement_sites: Arc::new(BTreeSet::new()),
                blocked_improvements: Arc::new(BTreeMap::new()),
                great_person_plots: BTreeMap::new(),
                blocked_promotions: Arc::new(BTreeMap::new()),
                host_band_promotions: Arc::new(BTreeMap::new()),
                blocked_strikes: Arc::new(BTreeSet::new()),
                host_war_blocks: Arc::new(BTreeSet::new()),
                host_war_type_permissions: Arc::new(BTreeMap::new()),
                host_envoy_permissions: Arc::new(BTreeMap::new()),
                host_levy_quotes: Arc::new(BTreeMap::new()),
                host_previews: Arc::new(BTreeMap::new()),
                blocked_trade_routes: Arc::new(BTreeSet::new()),
                blocked_policies: Arc::new(BTreeSet::new()),
                host_policy_choices: BTreeMap::new(),
                host_policy_windows: BTreeMap::new(),
                blocked_pantheons: Arc::new(BTreeSet::new()),
                blocked_districts: Arc::new(BTreeMap::new()),
                host_district_sites: Arc::new(BTreeMap::new()),
                host_wonder_sites: Arc::new(BTreeMap::new()),
                blocked_wonders: Arc::new(BTreeMap::new()),
                host_unavailable_wonders: Arc::new(BTreeSet::new()),
                blocked_production: Arc::new(BTreeMap::new()),
                blocked_purchases: Arc::new(BTreeMap::new()),
                host_buildable: Arc::new(BTreeMap::new()),
                host_laser_power_shortfalls: BTreeSet::new(),
                host_saved_work: Arc::new(BTreeMap::new()),
                host_research_quotes: Arc::new(BTreeMap::new()),
                host_research_base_rules: None,
                host_revealed_research: Arc::new(BTreeSet::new()),
                host_research_eligibility: Arc::new(BTreeMap::new()),
                host_unit_resource_prices: Arc::new(BTreeMap::new()),
                host_purchasable: Arc::new(BTreeMap::new()),
                host_plot_purchases: Arc::new(BTreeMap::new()),
                host_district_plots: Arc::new(BTreeMap::new()),
                host_district_capacity: Arc::new(BTreeMap::new()),
                host_competitions: Arc::new(Vec::new()),
                host_gate: None,
            }),
        };
        g.forest_at_start = g.forest_tiles();
        // Civilization VI decides *which* start a civilization is given from
        // its shipped StartBias rows. Reorder the major sites to honour them
        // before any seat is handed one; True Start Earth is already ordered
        // by the selected roster’s exact coordinates and must not be moved by
        // a generic bias afterward. Neither is a scenario, for the same
        // reason twice over: its seats are the two commanders' own, and a
        // fleet has no terrain preference to bias toward anyway.
        let mut spawns = spawns;
        if map_script != MapScript::TrueStartEarth && !map_script.is_scenario() {
            // On a copy of the stream, so the game that follows draws what it
            // would have drawn whoever asked for a start.
            let mut rng = g.rng.clone();
            let majors = &mut spawns[..num_players];
            mapgen::assign_starts_by_bias(&g.rules, &g.map, majors, &seated, &mut rng);
        }
        for (i, civ) in seated.iter().take(num_players).enumerate() {
            let mut player = Player::new(i, civ, false);
            player.team = teams.get(i).copied().flatten();
            g.players.push(player);
        }
        for (i, pos) in spawns.iter().take(num_players).enumerate() {
            if map_script.is_battlefield() {
                // A Tactics seat is dropped in as an army, plus at most the
                // one city its economy is granted through. Never a Settler:
                // the arena's single city is placed here at setup or the side
                // has none for the whole battle, so there is no decision
                // about where or whether to found and no early game spent
                // walking to a better spot. No handicap units either, because
                // the whole claim of the arena is that the two sides are even
                // and a difficulty bonus would decide the battle at setup.
                // Both seats receive the identical roster, laid out over
                // their own end of the field.
                if tactics.cities > 0 {
                    g.found_city_for(i, *pos, None);
                }
                // A flag stands exactly where this side's city would have:
                // the two are alternative answers to the same question, what
                // this side holds and the other side is coming for. Planted
                // before the army is laid out so the deployment can gather
                // around it.
                //
                // At sea it stands off the shore instead. A seat on the naval
                // globe is an island, and no fleet can sail onto one, so a
                // flag planted on the seat itself would be a flag the enemy
                // could never take — a capture-the-flag battle that can only
                // end on the clock. The anchorage is the honest equivalent:
                // the nearest open water to the seat, which is exactly the
                // tile an attacking fleet has to fight its way onto and the
                // defending one has to hold.
                if tactics.flag {
                    let site = if map_script.is_naval_battlefield() {
                        g.nearest_open_water(*pos)
                    } else {
                        Some(*pos)
                    };
                    if let Some(site) = site {
                        g.arena_flags.insert(i, site);
                    }
                }
                // A scenario deals each side its own historical order of
                // battle instead, on the ground that side actually held.
                if map_script.is_scenario() {
                    if map_script == MapScript::Trafalgar {
                        g.deploy_trafalgar_fleet(i);
                    } else {
                        g.deploy_historical_scenario(i, *pos);
                    }
                } else {
                    g.deploy_battlefield_army(i, *pos, map_script);
                }
                g.reveal(i, *pos, 3);
                continue;
            }
            g.spawn_unit("settler", i, *pos);
            g.spawn_unit("warrior", i, *pos);
            // Above Prince the AI seats open with extra soldiers, and their
            // first cities bring extra Settlers and Builders, as the shipped
            // `Eras.xml` bonus start table describes. An exempt seat opens
            // like a human one: Settler and Warrior only. A seat dealt its own
            // cheat level gets that level's units instead.
            g.deal_start_units(i, *pos);
            for _ in 0..seat_gift()
                .filter(|_| g.is_handicap_exempt(i))
                .map_or(0, |gift| gift.settlers)
            {
                g.spawn_unit("settler", i, *pos);
            }
            g.reveal(i, *pos, 3);
        }
        if map_script.is_battlefield() {
            // The two sides of an arena know perfectly well who they are
            // facing: they were set down at opposite ends of the same field
            // to fight each other. Making the introduction explicit keeps the
            // battle from waiting on somebody's line of sight to reach the
            // far wall before either army will act on the other.
            for first in 0..num_players {
                for second in (first + 1)..num_players {
                    g.record_contact(first, second);
                }
            }
        }
        let major_spawns: Vec<Pos> = spawns.iter().take(num_players).cloned().collect();
        // Seating order is the draw made above, not `CITY_STATE_NAMES`' and no
        // longer the roster's own order either. `city_states::seat_selection`
        // deals the six Suzerain types round-robin and, within a type, takes
        // the identity whose real site is farthest from the ones already
        // taken — so a world's city-states come from six types and six
        // continents rather than from the top of a list that runs through
        // Magna Graecia and the Levant in blocks. It still empties the shipped
        // forty-eight before reaching any other identity, so an ordinary game
        // seats only city-states the real game could have seated.
        //
        // `seats[i]` matches `minor_starts[i]`, which is what let the map
        // generator put each of them on its own ground.
        let seating: Vec<String> = city_state_seats
            .iter()
            .map(|index| g.rules.city_states.roster[*index].name.clone())
            .collect();
        // Only as many city-states as the ruleset has distinct identities for:
        // every modeled city-state carries its own Suzerain bonus, and two
        // seats sharing a name would share that bonus.
        let wanted = num_city_states.min(seating.len());
        if map_script != MapScript::TrueStartEarth && !map_script.is_scenario() {
            let mut rng = g.rng.clone();
            let minors = &mut spawns[num_players..];
            mapgen::assign_city_states_by_bias(&g.rules, &g.map, minors, &seating, &mut rng);
        }
        for pos in spawns.iter().skip(num_players) {
            if g.players.len() - num_players >= wanted {
                break;
            }
            // A spawn the generator had to pack in beside a neighbour is
            // relocated rather than abandoned; dropping it silently produced
            // games with a third of the city-states that were asked for.
            let Some(pos) = g.city_state_site(*pos, &major_spawns) else {
                continue;
            };
            let pid = g.players.len();
            let name = seating[pid - num_players].clone();
            g.players.push(Player::new(pid, &name, true));
            let city = g.found_city_for(pid, pos, Some(name.clone()));
            // Gathering Storm's Ancient-era minor start is two Warriors, with
            // one more per difficulty step from Emperor onward. City-states do
            // not receive the major AI's Builders or Settlers from the general
            // handicap table.
            let warriors = 2 + g.difficulty_spec().order.saturating_sub(4);
            for _ in 0..warriors {
                g.place_city_state_starting_unit("warrior", pid, pos);
            }
            // The shipped `StartingBuildings` table grants completed Ancient
            // Walls to every city-state from Immortal upward. Which rungs and
            // which building is `difficulties.json`'s to say now, rather than
            // a rung number and a wall pool written into the setup code.
            g.grant_starting_buildings(city);
        }
        // Rise & Fall always reserves a non-playable Free Cities seat. It is
        // dormant until the first Loyalty revolt, so it neither receives a
        // start nor consumes a turn in games where every city stays loyal.
        g.ensure_free_city_player();
        // No third force on a battlefield: barbarian camps on an arena a
        // dozen tiles across would decide more battles than the two sides do.
        let barbarians = barbarians && !map_script.is_battlefield();
        if barbarians {
            let pid = g.players.len();
            let mut barb = Player::new(pid, "Barbarians", true);
            barb.is_barbarian = true;
            g.players.push(barb);
            g.barb_pid = Some(pid);
            // BARBARIAN_CAMP_FIRST_TURN_PERCENT_OF_TARGET_TO_ADD: a third of
            // the world's camp target is already on the map when the game
            // opens, rather than a flat pair regardless of player count. Every
            // one of them lands in the dark beyond the starting positions —
            // nothing has moved yet, so the world's sight is worked out once
            // and the whole opening is placed against it.
            let watched = g.watched_by_the_majors();
            let opening = g.barbarian_camps_wanted(&watched) * 33 / 100;
            for _ in 0..opening.max(1) {
                g.spawn_camp_unwatched(&watched);
            }
        }
        g.open_in_start_era();
        g.maori_know_the_sea();
        g.open_age_thresholds();
        g.pay_start_era();
        // Each side of an arena is studying something from its first turn:
        // the arena chooses its own research, identically for both — after
        // the start era has dealt the techs the choice is made from.
        if g.is_arena() {
            for seat in 0..num_players {
                g.arena_auto_research(seat);
            }
        }
        g.refresh_great_person_offers();
        g.refresh_all_visibility();
        g
    }

    /// Give a city the completed buildings the shipped `StartingBuildings`
    /// table grants a city of its owner's kind at this difficulty.
    ///
    /// *Completed* is the whole of it. These are not a production head start
    /// and not a discount: they are standing when the game opens, with no
    /// technology behind them and nothing left to build. So the building goes
    /// into `buildings`, which is the list every yield, adjacency, tourism
    /// and defence rule in the engine reads, rather than into a counter of
    /// its own — a city-state at Deity is one the challenger has to breach,
    /// not one carrying a note that says it has walls.
    ///
    /// Anything with an outer defence tops the wall pool up exactly the way
    /// finishing it in a city does, through `city_max_wall_hp`, so a second
    /// tier or a mod's own walls need no arithmetic here.
    ///
    /// ⚠ `MinorOnly` is a partition, not a permission: a row is granted to
    /// city-states or to majors, never to both, which is why one flag decides
    /// each side. Every major-side row of the shipped table is keyed on the
    /// start era and carries no `MinDifficulty` at all, so with the shipped
    /// ladder this reaches only city-states.
    fn grant_starting_buildings(&mut self, cid: u32) {
        let minor = self.players[self.cities[&cid].owner].is_minor;
        let granted: Vec<Name> = self
            .difficulty_spec()
            .starting_buildings
            .iter()
            .filter(|row| row.minor_only == minor)
            .map(|row| Name::new(&row.building))
            .collect();
        for building in granted {
            if self.cities[&cid].buildings.contains(&building) {
                continue;
            }
            let outer_defense = self.rules.buildings[&building].outer_defense;
            // Setup runs before `open_in_start_era` moves the world era, so a
            // start-era grant is stamped with the Ancient era the shipped row
            // itself names.
            let era = self.world_era;
            let city = self.cities.get_mut(&cid).unwrap();
            city.buildings.push(building);
            city.building_eras.insert(building, era);
            if outer_defense > 0 {
                let pool = self.city_max_wall_hp(&self.cities[&cid]);
                let city = self.cities.get_mut(&cid).unwrap();
                city.wall_hp = (city.wall_hp + outer_defense).min(pool);
            }
        }
    }

    /// Where a city-state assigned to `preferred` should actually settle.
    /// That tile is used when it clears every major start and existing city by
    /// the stock four-tile minimum; otherwise the roomiest legal tile on the
    /// map stands in, and `None` means the map has no room left at all.
    fn city_state_site(&self, preferred: Pos, major_spawns: &[Pos]) -> Option<Pos> {
        let clear = |pos: Pos| {
            major_spawns
                .iter()
                .all(|start| self.wdist(pos, *start) >= 4)
                && self.cities.values().all(|c| self.wdist(pos, c.pos) >= 4)
        };
        if clear(preferred) {
            return Some(preferred);
        }
        self.map
            .tiles
            .values()
            .filter(|tile| {
                !self.rules.is_water(tile)
                    && self.rules.is_passable(tile)
                    && tile.improvement.is_none()
                    && tile.owner_city.is_none()
                    && clear(tile.pos)
            })
            .max_by_key(|tile| {
                let room = major_spawns
                    .iter()
                    .map(|start| self.wdist(tile.pos, *start))
                    .chain(self.cities.values().map(|c| self.wdist(tile.pos, c.pos)))
                    .min()
                    .unwrap_or(i32::MAX);
                (room, tile.pos)
            })
            .map(|tile| tile.pos)
    }

    /// Setup can grant more same-class units than fit on a coastal city's
    /// center and first ring. Ordinary production rightly fails when that local
    /// placement area is full; starting forces instead spill into the nearest
    /// legal empty tile inside the city-state's local defense area.
    /// The army one side of a Tactics battlefield is dropped in with, on an
    /// arena of `tiles` hexes of ground.
    ///
    /// A company is the Ancient counter cycle entire, so that no unit on the
    /// field is without something that beats it and something it beats:
    /// melee, anti-cavalry that punishes a charge, ranged that punishes
    /// standing still, and the light and heavy horse that punish an
    /// unsupported flank. Both sides receive the same list, so what separates
    /// them is where they put it.
    ///
    /// Bigger fields take more companies, at a constant density of roughly
    /// one unit per twelve hexes of ground — the same battle on more room
    /// rather than the same army wandering a larger map looking for it.
    pub fn battlefield_army(tiles: usize, script: MapScript) -> Vec<&'static str> {
        const COMPANY: [&str; 8] = [
            "warrior",
            "warrior",
            "spearman",
            "spearman",
            "archer",
            "archer",
            "horseman",
            "heavy_chariot",
        ];
        // A squadron is the Ancient naval cycle entire, which is a shorter
        // cycle than the land one: the ruleset gives the age exactly two
        // warships, and they answer each other. The galley closes and boards,
        // which is what punishes a quadrireme for keeping its distance; the
        // quadrireme shoots, which is what punishes a galley for crossing the
        // open water between them. There is no third arm at sea in this era —
        // no anti-cavalry to hold a line and no horse to turn a flank — so
        // the squadron is an even split rather than the land company's spread
        // across five roles.
        const SQUADRON: [&str; 8] = [
            "galley",
            "quadrireme",
            "galley",
            "quadrireme",
            "galley",
            "quadrireme",
            "galley",
            "quadrireme",
        ];
        // Bigger fields take more companies, but only up to two. Density is
        // not the point past that: a Tactics battle is decided by what a
        // manageable force does with the room it has, and a diameter-20 globe
        // filled to a constant one-unit-per-twelve-hexes would be a different
        // mode — hundreds of units a side, and a turn spent issuing orders
        // rather than a battle. The larger globes are deliberately the same
        // battle given more room to be fought over.
        let companies = tiles.div_ceil(100).clamp(1, 2);
        let order = if script.is_naval_battlefield() {
            &SQUADRON
        } else {
            &COMPANY
        };
        order
            .iter()
            .cycle()
            .take(order.len() * companies)
            .copied()
            .collect()
    }

    /// The closest water a ship could be on to `anchor`, or `None` if there is
    /// none within reach of it.
    ///
    /// Ties break on position so the same world always answers the same tile:
    /// a naval arena plants its flag with this, and a flag that moved between
    /// two runs of the same seed would make the battle unreproducible.
    fn nearest_open_water(&self, anchor: Pos) -> Option<Pos> {
        // Four rings out. A seat on the naval globe is an islet a handful of
        // tiles across with open sea around it, so the answer is normally one
        // or two steps away; the radius is a bound on the search rather than a
        // distance the water is expected to be at.
        let mut candidates = self.wdisk(anchor, 4);
        candidates.sort_by_key_shared(|pos| (self.wdist(anchor, *pos), *pos));
        candidates.into_iter().find(|pos| {
            self.map
                .get(*pos)
                .is_some_and(|tile| self.rules.is_passable(tile) && self.rules.is_water(tile))
        })
    }

    /// Set out one side's opening army on a Tactics battlefield.
    ///
    /// The army is laid out over the side's own end of the field, working
    /// outward from its start, rather than stacked on the start itself: a
    /// column of units on one hex is not a formation, it is a queue, and the
    /// first turns of the battle would be spent unstacking it. Only one
    /// military unit stands on a hex, so "the next free ground outward" is
    /// the whole rule.
    ///
    /// Which tiles count as "outward" is the one thing the element changes. A
    /// column forms on dry ground and a squadron forms on open water, so the
    /// search is filtered to the element the roster can actually stand on —
    /// `is_passable` alone would seat a galley on a hill, since a land tile is
    /// passable to something. On the naval globe the anchor is the seat's
    /// island, so the squadron rings the shore it sails from.
    fn deploy_battlefield_army(&mut self, pid: usize, anchor: Pos, script: MapScript) {
        let afloat = script.is_naval_battlefield();
        let mut ground: Vec<Pos> = self
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| {
                let tile = &self.map.tiles[pos];
                self.rules.is_passable(tile) && self.rules.is_water(tile) == afloat
            })
            .collect();
        ground.sort_by_key_shared(|pos| (self.wdist(anchor, *pos), *pos));
        let mut cursor = 0;
        for kind in Self::battlefield_army(self.map.tiles.len(), script) {
            while ground
                .get(cursor)
                .is_some_and(|pos| !self.unit_ids_at(*pos).is_empty())
            {
                cursor += 1;
            }
            let Some(pos) = ground.get(cursor).copied() else {
                // The arena ran out of ground. Every offered size has room for
                // its own roster several times over, so this is a floor under
                // a hand-built field rather than a case the mode reaches.
                break;
            };
            cursor += 1;
            // Whatever this civilization fields in that unit's place, which
            // with unique units switched off is the stock unit itself. Only
            // the replacements reach the opening roster: a unique that
            // replaces nothing — Sumeria's War Cart, Egypt's Maryannu Chariot
            // Archer — is an addition to a build menu in the shipped rules
            // rather than a substitution, and stays one here.
            let kind = self.player_unit_replacement(pid, Name::new(kind));
            self.spawn_unit(kind.as_str(), pid, pos);
        }
    }

    /// Set out one side's fleet for the Trafalgar scenario.
    ///
    /// Nothing is searched for and nothing is scaled: every ship goes on the
    /// tile [`crate::trafalgar`] records her on, because the position is the
    /// thing the scenario is claiming and a deployment that drifted to the
    /// nearest free water would quietly stop being Trafalgar. The tables are
    /// held to that promise by their own tests — sixty distinct tiles, all of
    /// them open water on the chart — so a tile that is somehow occupied here
    /// is a bug in the caller rather than a case to place around, and the ship
    /// is left off rather than moved somewhere she was not.
    ///
    /// No unique-unit substitution: `TacticsRules::for_script` switches uniques
    /// off for every scenario, and a Sea Dog in Nelson's line would be a claim
    /// about England that this battle is not making.
    ///
    /// Each ship is granted the promotions her rate is worth — see
    /// `trafalgar::rate_promotions`, which is where that ladder is argued.
    /// Granted at setup rather than earned, which is the only difference
    /// between this and a veteran unit; the engine reads a promotion off the
    /// unit and never asks how it got there.
    fn deploy_trafalgar_fleet(&mut self, pid: usize) {
        for ship in crate::trafalgar::fleet(pid) {
            let pos = crate::hex::offset_to_axial(ship.at.0, ship.at.1);
            debug_assert!(
                self.map
                    .get(pos)
                    .is_some_and(|tile| self.rules.is_water(tile)),
                "{} was ordered onto ({}, {}), which is not water",
                ship.name,
                ship.at.0,
                ship.at.1
            );
            if self.map.get(pos).is_none() || !self.unit_ids_at(pos).is_empty() {
                continue;
            }
            let uid = self.spawn_unit(crate::trafalgar::SHIP_OF_THE_LINE, pid, pos);
            let promotions = crate::trafalgar::rate_promotions(ship.guns);
            let unit = self.units.get_mut(&uid).unwrap();
            unit.promotions
                .extend(promotions.iter().map(|name| Name::new(name)));
            // A unit's level is what its promotion count has bought, so the
            // two are set together rather than left to disagree on the HUD.
            unit.level = 1 + promotions.len() as i32;
            // The flag officer aboard, if any: every flagship is better
            // handled, and a good enough admiral is worth a fighting tier as
            // well. `trafalgar::admiral_formation` argues where that line sits.
            if ship.stars > 0 {
                unit.bonus_moves += crate::trafalgar::ADMIRAL_MOVEMENT_BONUS;
                unit.formation = crate::trafalgar::admiral_formation(ship.stars);
            }
        }
    }

    /// Deploy a catalogue scenario's compact order of battle around its fixed
    /// chart anchor.  The scenario data names real ruleset units, so the
    /// briefing and the opening board agree even though the engine compresses
    /// a regiment, squadron, or carrier group into one Civ-style unit.
    fn deploy_historical_scenario(&mut self, pid: usize, anchor: Pos) {
        let Some(units) = crate::historical_scenarios::force_units(self.map_script, pid) else {
            return;
        };
        // Along the line this side actually formed on, where the battle's own
        // chart draws one: an army that stood in a line should open in a line,
        // not in a clump around one tile. `front_tiles` orders the ground
        // along the front first and away from it second, and the plan names
        // the historically decisive wing first, so the order of battle fills
        // from that wing outward. A force with both feet and keels — an
        // amphibious landing — needs both elements ordered, so each is asked
        // for separately and the unit's own domain picks between them.
        let plan = crate::historical_scenarios::by_script(self.map_script)
            .and_then(|scenario| crate::historical_terrain::by_id(scenario.id));
        let line = |water: bool| {
            plan.map(|plan| crate::historical_terrain::front_tiles(&self.map, plan, pid, water))
        };
        let (ashore, afloat) = (line(false), line(true));
        let mut ground: Vec<Pos> = self.map.tiles.keys().copied().collect();
        ground.sort_by_key_shared(|position| (self.wdist(anchor, *position), *position));
        for kind in units {
            let Some(spec) = self.rules.units.get(kind) else {
                continue;
            };
            let wants_water = spec.domain.as_deref() == Some("sea");
            let standing = if wants_water { &afloat } else { &ashore };
            let open = |position: &Pos| {
                self.map.get(*position).is_some_and(|tile| {
                    self.rules.is_passable(tile)
                        && self.rules.is_water(tile) == wants_water
                        && self.unit_ids_at(*position).is_empty()
                })
            };
            // The front first; the anchor's own neighbourhood is the fallback
            // for a piece the drawn line has no room for, and for the charts
            // that carry their own deployment (Trafalgar).
            let position = standing
                .as_ref()
                .and_then(|line| line.iter().copied().find(open))
                .or_else(|| ground.iter().copied().find(open));
            if let Some(position) = position {
                self.spawn_unit(kind, pid, position);
            }
        }
    }

    pub fn difficulty_spec(&self) -> &DifficultySpec {
        &self.rules.difficulties[&self.difficulty]
    }

    /// ⭐ The rung whose yield bonus (`ai_yield_pct`) a handicapped AI seat
    /// plays: the game's own rung unless `ai_yield_rung` names another (a key
    /// this ruleset lacks falls back to the game's rung). Every discrete grant
    /// — bonus start units, era boosts, combat strength, experience — always
    /// reads [`Game::difficulty_spec`]: a calibrated rival field keeps the
    /// rung's start and fight and converts a lower rung's percentage.
    pub fn handicap_yield_spec(&self) -> &DifficultySpec {
        self.ai_yield_rung
            .as_ref()
            .and_then(|rung| self.rules.difficulties.get(rung))
            .unwrap_or_else(|| self.difficulty_spec())
    }

    pub fn speed_spec(&self) -> &SpeedSpec {
        &self.rules.speeds[&self.speed]
    }

    pub fn is_human_seat(&self, pid: usize) -> bool {
        self.human_seats.contains(&pid)
    }

    /// The place on the scale of cheating this major seat was dealt for
    /// itself (`Game::seat_cheat_levels`), 0 to 6. `None` for a seat that
    /// plays the game's rung, and for a city-state or the barbarians, which
    /// are on neither side of the difficulty bargain.
    pub fn seat_cheat_level(&self, pid: usize) -> Option<usize> {
        let level = *self.seat_cheat_levels.get(&pid)?;
        self.players
            .get(pid)
            .is_some_and(|player| !player.is_minor && !player.is_barbarian)
            .then_some(level)
    }

    /// ⭐ THE RUNG WHOSE AI BONUSES THIS SEAT PLAYS WITH, or `None` for a seat
    /// on no AI side of the bargain. One answer for every discrete grant the
    /// ladder makes an AI: bonus start units, era boosts, Combat Strength and
    /// experience. A seat dealt its own cheat level reads that level's rung
    /// (`Rules::cheat_rung`; level 0 is `None`), whoever plays it. Any other
    /// major reads the game's rung (at a Prince table Prince's, which makes no
    /// discrete grant) unless a person holds it or it is exempt.
    /// The yield percentage is `handicap_yield_pct`'s to say, because an
    /// undealt seat's may sit on another rung (`ai_yield_rung`) and a Prince
    /// table with nobody outside the bargain pays none (`rung_yield_pct`).
    pub fn ai_handicap_spec(&self, pid: usize) -> Option<&DifficultySpec> {
        if let Some(level) = self.seat_cheat_level(pid) {
            return (level > 0).then(|| self.rules.cheat_rung(level)).flatten();
        }
        (self.takes_handicap(pid) && !self.is_human_seat(pid)).then(|| self.difficulty_spec())
    }

    /// Whether this seat was declared to play the rung without its handicap
    /// (`Game::handicap_exempt`). Read by every handicap the rung applies to
    /// a major, so one set covers yields, strength, XP, start units, era
    /// boosts and the below-Prince human bonuses alike.
    /// Experiment only: `builders` free Builders in the capital every 30 turns.
    pub(crate) fn gift_builders(&mut self, pid: usize) {
        if let Some(gift) = seat_gift().filter(|_| self.is_handicap_exempt(pid)) {
            if gift.ships > 0 && self.turn == gift.ships {
                for tech in [
                    crate::name!("sailing"),
                    crate::name!("shipbuilding"),
                    crate::name!("celestial_navigation"),
                    crate::name!("cartography"),
                ] {
                    if !self.players[pid].techs.contains(&tech) {
                        self.grant_free_technology(pid, tech);
                    }
                }
            }
            *HIDDEN_RIVAL_CITIES.lock().unwrap() = self
                .cities
                .values()
                .filter(|city| {
                    let owner = &self.players[city.owner];
                    city.owner != pid && owner.alive && !owner.is_minor && !owner.is_barbarian
                })
                .filter(|city| !self.players[pid].explored.contains(&city.pos))
                .map(|city| (city.owner, city.pos))
                .collect();
            // Rival cities on our capital's landmass (`true`) or off it.
            for (from, ours) in [(gift.sight_land, true), (gift.sight_sea, false)] {
                if from == 0 || self.turn < from || (self.turn - from) % 10 != 0 {
                    continue;
                }
                let Some(home) = self
                    .player_city_ids(pid)
                    .first()
                    .map(|cid| self.cities[cid].pos)
                else {
                    continue;
                };
                let mut ground: std::collections::BTreeSet<Pos> = [home].into();
                let mut queue = vec![home];
                while let Some(at) = queue.pop() {
                    for next in self.nbrs(at) {
                        let walk = self.map.get(next).is_some_and(|tile| {
                            self.rules.is_passable(tile) && !self.rules.is_water(tile)
                        });
                        if walk && ground.insert(next) {
                            queue.push(next);
                        }
                    }
                }
                let seats: Vec<Pos> = self
                    .cities
                    .values()
                    .filter(|city| {
                        city.owner != pid
                            && !self.players[city.owner].is_minor
                            && !self.players[city.owner].is_barbarian
                            && ground.contains(&city.pos) == ours
                    })
                    .map(|city| city.pos)
                    .collect();
                for pos in seats {
                    self.reveal(pid, pos, 2);
                }
            }
            if gift.sight > 0 && self.turn >= gift.sight && (self.turn - gift.sight) % 10 == 0 {
                let seats: Vec<Pos> = self
                    .cities
                    .values()
                    .filter(|city| {
                        city.owner != pid
                            && !self.players[city.owner].is_minor
                            && !self.players[city.owner].is_barbarian
                    })
                    .map(|city| city.pos)
                    .collect();
                for pos in seats {
                    self.reveal(pid, pos, 2);
                }
            }
        }
        let Some(count) = seat_gift().map(|gift| gift.builders).filter(|count| {
            *count > 0
                && self.turn % 30 == 0
                && (30..=150).contains(&self.turn)
                && self.is_handicap_exempt(pid)
                && self.players[pid].alive
        }) else {
            return;
        };
        if let Some(pos) = self
            .player_city_ids(pid)
            .first()
            .map(|cid| self.cities[cid].pos)
        {
            for _ in 0..count {
                self.spawn_unit("builder", pid, pos);
            }
        }
    }

    pub fn is_handicap_exempt(&self, pid: usize) -> bool {
        self.handicap_exempt.contains(&pid)
    }

    /// One of the four space projects a Science victory is built from.
    pub fn is_space_project(project: &str) -> bool {
        matches!(
            project,
            "launch_earth_satellite"
                | "launch_moon_landing"
                | "launch_mars_colony"
                | "exoplanet_expedition"
        )
    }

    /// Projects.SpaceRace includes the four launches and both laser stations.
    /// Train Astronauts uses the same district but has SpaceRace = 0.
    pub(crate) fn is_space_race_project(project: &str) -> bool {
        Self::is_space_project(project)
            || matches!(
                project,
                "lagrange_laser_station" | "terrestrial_laser_station"
            )
    }

    /// Whether `pid` leaves `wonder` to others under
    /// [`GameOptions::ai_leaves_the_statue`]: the Statue of Liberty, for a
    /// handicapped AI major. Such a seat is offered no site for it, so no
    /// production writer, Builder charge or Great Engineer of its own can go
    /// into it. Always false when the option is unset, and from the turn
    /// [`GameOptions::ai_statue_opens`] names.
    pub fn wonder_left_to_others(&self, pid: usize, wonder: Name) -> bool {
        self.ai_leaves_the_statue
            && !self.rivals_may_build_the_statue(pid)
            && wonder == crate::name!("statue_of_liberty")
            && self.calibrated_rival_seat(pid)
    }

    /// Whether a calibrated rival seat may build the Statue of Liberty now:
    /// from the turn [`GameOptions::ai_statue_opens`] names, or to contest a
    /// leader with eight points or more.
    pub fn rivals_may_build_the_statue(&self, pid: usize) -> bool {
        self.ai_statue_opens.is_some_and(|opens| self.turn >= opens)
            || self.contests_the_leader(pid, 8)
    }

    /// Whether `pid` is a calibrated rival seat that contests the leader of the
    /// Diplomatic race ([`GameOptions::ai_contests_diplomacy`]): another major
    /// holds `points` or more, and more than `pid` does.
    pub fn contests_the_leader(&self, pid: usize, points: i64) -> bool {
        self.ai_contests_diplomacy
            && self.calibrated_rival_seat(pid)
            && self.players.iter().any(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && !self.same_team(pid, other.id)
                    && other.dvp >= points
                    && other.dvp > self.players[pid].dvp
            })
    }

    /// Whether a calibrated rival's religious unit lets a chance to attack a
    /// religious unit of the seat under test on `target` go by this turn
    /// ([`GameOptions::ai_theological_attack_pct`]). One draw per unit and
    /// turn, from the seed, so a replay repeats it and a lower share attacks on
    /// a subset of the same turns.
    pub(crate) fn rival_apostle_passes(&self, uid: u32, target: Pos) -> bool {
        const HURT_BELOW: i32 = 70;
        let Some((healthy, hurt)) = self.ai_theological_attack_pct else {
            return false;
        };
        if !self
            .units
            .get(&uid)
            .is_some_and(|unit| self.calibrated_rival_seat(unit.owner))
        {
            return false;
        }
        let Some(hp) = self
            .units_at(target)
            .into_iter()
            .map(|other| &self.units[&other])
            .filter(|other| self.is_handicap_exempt(other.owner))
            .map(|other| other.hp)
            .min()
        else {
            return false;
        };
        let share = if hp < HURT_BELOW { hurt } else { healthy };
        let mut draw = self.seed ^ (u64::from(self.turn) << 32) ^ (u64::from(uid) << 8);
        draw = (draw ^ (draw >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        draw = (draw ^ (draw >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        draw ^= draw >> 31;
        draw % 100 >= u64::from(share)
    }

    /// A handicapped AI major: the seats the calibration knobs reach.
    fn calibrated_rival_seat(&self, pid: usize) -> bool {
        self.players
            .get(pid)
            .is_some_and(|player| player.is_major())
            && !self.is_handicap_exempt(pid)
            && !self.is_human_seat(pid)
    }

    /// The factor on `project`'s cost for `pid`: `ai_space_project_cost_pct`
    /// over 100 for a space race project (the four launches and the laser
    /// stations) built by a handicapped AI major, else 1. Always 1 when the option is unset, which every live game
    /// and every save written before it is.
    pub fn space_project_cost_scale(&self, pid: usize, project: &str) -> f64 {
        match self.ai_space_project_cost_pct {
            Some(pct)
                if Self::is_space_race_project(project) && self.calibrated_rival_seat(pid) =>
            {
                f64::from(pct) / 100.0
            }
            _ => 1.0,
        }
    }

    /// Whether `pid` may start `project` under `ai_space_tech_floor`: a
    /// handicapped AI major needs that many techs for a space project. Always
    /// true when the option is unset.
    pub fn space_project_tech_floor_met(&self, pid: usize, project: &str) -> bool {
        match self.ai_space_tech_floor {
            Some(floor) if Self::is_space_project(project) && self.calibrated_rival_seat(pid) => {
                self.players[pid].techs.len() >= floor as usize
            }
            _ => true,
        }
    }

    /// Whether this world is a Tactics arena rather than a Civ world.
    ///
    /// The map script is the mode's only marker — there is no separate mode
    /// field on `Params` or on a save — so everything the arena decides
    /// differently asks this. What it decides: the two sides are dropped in
    /// as armies and nothing else, no city is ever founded, an army costs
    /// nothing to keep because there is no empire behind it to earn the gold,
    /// and a side is alive exactly as long as it still has a unit standing.
    #[inline]
    pub fn is_arena(&self) -> bool {
        self.map_script.is_battlefield()
    }

    /// The Science an arena hands one side this turn.
    ///
    /// A pace rather than a figure, because a technology's cost climbs some
    /// seventeenfold from the Ancient era to the Information one: any flat
    /// grant either floods the opening or stalls halfway up the tree. Dividing
    /// what the current research actually costs by the configured pace lands
    /// an unlock every `turns_per_tech` turns in every era and at every game
    /// speed, identically for both sides, with no table to keep current.
    fn arena_science(&self, pid: usize) -> f64 {
        let pace = self.tactics.turns_per_tech;
        if pace == 0 {
            return 0.0;
        }
        // Before a side has chosen what to research, price the pace against
        // the cheapest thing it could choose: the overflow it banks is then
        // worth about one turn of the research it is about to start, rather
        // than of some Information-era tech it cannot reach.
        let cost = match self.players[pid].research.clone() {
            Some(tech) => self.tech_cost(tech.as_str()),
            None => self
                .rules
                .techs
                .keys()
                .filter(|name| !self.players[pid].techs.contains(*name))
                .map(|name| self.tech_cost(name.as_str()))
                .fold(f64::INFINITY, f64::min),
        };
        // The whole tree is researched: there is nothing left to pace toward.
        if !cost.is_finite() {
            return 0.0;
        }
        cost / f64::from(pace)
    }

    /// Pick an arena side's next technology for it.
    ///
    /// Research on a battlefield is a pace, not a decision. `turns_per_tech`
    /// says how often the tree moves, and it moves the same way for both
    /// sides — the cheapest technology either can reach, ties broken by
    /// name — so the two armies stay armed alike and nobody is ever asked
    /// to choose. Runs at the top of a side's turn before the pace is paid,
    /// so the Science lands on a technology rather than in overflow, and
    /// once when the arena is built, so a side is studying something from
    /// its first turn. A pace of 0 freezes the tree and picks nothing.
    fn arena_auto_research(&mut self, pid: usize) {
        if self.tactics.turns_per_tech == 0 || self.players[pid].research.is_some() {
            return;
        }
        let pick = self.available_techs(pid).into_iter().min_by(|a, b| {
            self.tech_cost(a.as_str())
                .total_cmp(&self.tech_cost(b.as_str()))
                .then_with(|| a.cmp(b))
        });
        if let Some(tech) = pick {
            self.begin_research(pid, tech.as_str());
        }
    }

    /// What an arena grants one side each turn, over and above whatever its
    /// city produces. Empty on a world, which earns its yields instead.
    ///
    /// Per side rather than per city on purpose: a side set up with no city
    /// still techs and still banks upgrade money, which is what keeps the
    /// zero-city arena a real option. Both the turn and the observer read
    /// this, so the panel cannot drift from what is actually collected.
    pub fn arena_side_yields(&self, pid: usize) -> Yields {
        if !self.is_arena() {
            return Yields::default();
        }
        Yields {
            gold: f64::from(self.tactics.gold),
            science: self.arena_science(pid),
            ..Yields::default()
        }
    }

    /// Whether an arena will let a city build this item.
    ///
    /// The mode is a tactical testbed, so the only thing worth spending
    /// Production on is something that fights. `military` covers the 69 units
    /// that do; `support` covers the 9 that make them better at it — the
    /// battering ram and siege tower that get them through walls, the medic,
    /// the observation balloon. Everything else a city could queue —
    /// buildings, districts, wonders, projects, Settlers, Builders, Traders —
    /// is either meaningless on a bounded arena or would turn the battle into
    /// the empire game the mode exists to strip away.
    pub fn arena_allows_production(&self, item: &Item) -> bool {
        let unit = match item {
            Item::Unit { unit } => *unit,
            Item::Formation { unit, .. } => *unit,
            _ => return false,
        };
        self.rules.units.get_interned(unit).is_some_and(|spec| {
            matches!(spec.class.as_str(), "military" | "support")
                // And a civilization's own units only when the match asked
                // for them. Off, the two build menus are the same menu, so
                // whatever separates the two sides is play rather than
                // roster.
                && (self.tactics.unique_units || spec.unique_to.is_none())
                // At sea, only what can put to sea. A naval battlefield's
                // city stands on an islet a few tiles across, and every enemy
                // in the battle is afloat: a chariot built there has nowhere
                // to march and nothing it can reach. Measured on a diameter-8
                // ocean, an ungated side spent most of a sixty-turn battle's
                // production on land units that never left their own island —
                // which is not a handicap, since both sides do it, but it is
                // half the arena's economy going nowhere.
                && (!self.map_script.is_naval_battlefield()
                    || spec.domain.as_deref() == Some("sea"))
        })
    }

    /// Handicaps reach the major civilizations only: city-states and
    /// barbarians are not on either side of the difficulty bargain, and a
    /// seat in `handicap_exempt` has stepped out of it on purpose.
    fn takes_handicap(&self, pid: usize) -> bool {
        !self.is_handicap_exempt(pid)
            && self
                .players
                .get(pid)
                .is_some_and(|player| !player.is_minor && !player.is_barbarian)
    }

    /// Whether this seat may take a new tile with its own Culture or Gold.
    ///
    /// `CivilizationLevels` grants both to `CIVILIZATION_LEVEL_FULL_CIV`
    /// alone: `CanAnnexTilesWithCulture` and `CanAnnexTilesWithGold` are 0 for
    /// `CITY_STATE`, `FREE_CITIES` and `TRIBE`. A city-state's territory grows
    /// only through `CanAnnexTilesWithReceivedInfluence` — one tile per Envoy
    /// it receives from its Suzerain — which `do_send_envoy` and liberation
    /// already pay. Barbarian camps and Free Cities never annex at all.
    pub(crate) fn annexes_tiles_with_own_yields(&self, pid: usize) -> bool {
        self.players
            .get(pid)
            .is_some_and(|player| !player.is_minor && !player.is_barbarian)
    }

    /// The percentage the game's rung adds to an undealt AI seat's yields,
    /// before the calibration knobs of [`Game::handicap_yield_pct`].
    ///
    /// Prince pays Civilization VI's AI one step (+8% Science, Culture and
    /// Faith, +20% Production and Gold) and its human nothing. A Prince table
    /// with no person and no exempt seat is this project's base-rules table:
    /// every chair stands for a CIVVIS seat, which the game pays nothing, so
    /// nobody is paid there. From King up such a table asks for the rung's
    /// bonuses and gets them.
    pub fn rung_yield_pct(&self) -> Yields {
        if self.difficulty == "prince"
            && self.ai_yield_rung.is_none()
            && self.human_seats.is_empty()
            && self.handicap_exempt.is_empty()
        {
            return Yields::default();
        }
        self.handicap_yield_spec().ai_yield_pct
    }

    /// Percentage added to each of this seat's city yields. Food is never
    /// handicapped — the shipped scaling covers the four spendable yields and
    /// Faith, and growth stays on the honest curve.
    pub fn handicap_yield_pct(&self, pid: usize) -> Yields {
        if let Some(gift) = seat_gift().filter(|_| self.is_handicap_exempt(pid)) {
            let mut sum = Yields::default();
            for (_, _, y) in gift
                .yields
                .iter()
                .filter(|(from, to, _)| (*from..*to).contains(&self.turn))
            {
                sum.food += y.food;
                sum.production += y.production;
                sum.gold += y.gold;
                sum.science += y.science;
                sum.culture += y.culture;
                sum.faith += y.faith;
            }
            return sum;
        }
        // A seat dealt its own cheat level converts that level's percentage,
        // whole: the calibration knobs below are the undealt rival field's.
        if !self.seat_cheat_levels.is_empty() && self.seat_cheat_level(pid).is_some() {
            return self
                .ai_handicap_spec(pid)
                .map(|spec| spec.ai_yield_pct)
                .unwrap_or_default();
        }
        if !self.takes_handicap(pid) || self.is_human_seat(pid) {
            return Yields::default();
        }
        let mut pct = if self.ai_yield_rung.is_none() {
            let power = UnitPowerTable::get(&self.rules);
            match self.difficulty.as_str() {
                "deity" => power
                    .deity_yield_pct
                    .unwrap_or_else(|| self.handicap_yield_spec().ai_yield_pct),
                _ => self.rung_yield_pct(),
            }
        } else {
            self.rung_yield_pct()
        };
        // `GameOptions::ai_late_science_pct`: from the late mark the rival's
        // Science, bonus included, is that share of what it was.
        if let Some(keep) = self.ai_late_science_pct {
            if self.turn >= self.standard_duration(AI_LATE_SCIENCE_FROM_STANDARD) {
                pct.science = (100.0 + pct.science) * f64::from(keep) / 100.0 - 100.0;
            }
        }
        self.on_the_live_curve(pct)
    }

    /// Everything bought with a stockpiled yield scales by the game speed:
    /// production, research, and civic costs alike.
    pub fn speed_cost_mult(&self) -> f64 {
        self.speed_spec().cost_pct / 100.0
    }

    // -------------------------------------------------------------- agendas

    /// The historical agenda this civilization's leader follows, if any.
    pub fn agenda_of(&self, pid: usize) -> Option<&AgendaSpec> {
        let player = self.players.get(pid)?;
        if !player.is_major() {
            return None;
        }
        let civ = self.rules.civs.get(player.civ.as_str())?;
        self.rules.agendas.get(civ.agenda.as_ref()?)
    }

    /// Whether this leader carries a named preference trait, as the shipped
    /// leader data names them (`expansionist`, `aggressive_military`, …).
    pub fn leader_trait(&self, pid: usize, name: &str) -> bool {
        self.players
            .get(pid)
            .and_then(|player| self.rules.civs.get(player.civ.as_str()))
            .is_some_and(|civ| civ.traits.iter().any(|trait_name| trait_name == name))
    }

    /// What `observer`'s agenda makes of `subject`, from -30 (this leader
    /// holds them in contempt) to +30 (this leader approves).
    ///
    /// Agendas come in two shapes. Most weigh the subject against how the
    /// rest of the world is doing — Trajan compares your territory to
    /// everyone's, so being the smallest empire among giants reads worse than
    /// being small in a small world. The rest are inherently relational:
    /// Pericles cares about your envoys against his, and nothing about
    /// anyone else's.
    pub fn agenda_opinion(&self, observer: usize, subject: usize) -> f64 {
        self.agenda_opinion_reading(observer, subject, &mut |pid, measure| {
            self.agenda_measure(pid, measure)
        })
    }

    /// `agenda_opinion` with the comparative measures supplied by `read`, so
    /// that a caller scoring every pair need work each one out only once.
    fn agenda_opinion_reading(
        &self,
        observer: usize,
        subject: usize,
        read: &mut dyn FnMut(usize, &str) -> f64,
    ) -> f64 {
        if observer == subject {
            return 0.0;
        }
        let Some(agenda) = self.agenda_of(observer) else {
            return 0.0;
        };
        if self
            .players
            .get(subject)
            .is_none_or(|player| !player.is_major() || !player.alive)
        {
            return 0.0;
        }
        let direction = if agenda.approves_of == "less" {
            -1.0
        } else {
            1.0
        };
        let raw = match agenda.measure.as_str() {
            // Relational measures already carry their own sign and scale.
            "city_state_rivalry" => self.city_state_rivalry(observer, subject),
            "loyalty_to_friends" => self.loyalty_to_friends(observer, subject),
            "shared_luxuries" => self.shared_luxuries(observer, subject),
            "trustworthiness" => self.trustworthiness(observer, subject),
            // Comparative measures are scored against the rest of the world.
            other => {
                let value = read(subject, other);
                let peers: Vec<f64> = self
                    .players
                    .iter()
                    .filter(|player| player.alive && player.is_major() && player.id != subject)
                    .map(|player| read(player.id, other))
                    .collect();
                if peers.is_empty() {
                    return 0.0;
                }
                let reference = peers.iter().sum::<f64>() / peers.len() as f64;
                (value - reference) / reference.max(1.0)
            }
        };
        (direction * raw * 30.0).clamp(-30.0, 30.0)
    }

    /// The comparative measures, each a plain count for one civilization.
    fn agenda_measure(&self, pid: usize, measure: &str) -> f64 {
        match measure {
            "territory" => self
                .player_city_ids(pid)
                .iter()
                .map(|cid| self.cities[cid].owned_tiles.len() as f64)
                .sum(),
            "military" => self.military_power(pid),
            "wonders" => self
                .player_city_ids(pid)
                .iter()
                .map(|cid| self.cities[cid].wonders.len() as f64)
                .sum(),
            "districts_per_city" => {
                let cities = self.player_city_ids(pid);
                if cities.is_empty() {
                    return 0.0;
                }
                cities
                    .iter()
                    .map(|cid| self.cities[cid].districts.len() as f64)
                    .sum::<f64>()
                    / cities.len() as f64
            }
            _ => 0.0,
        }
    }

    /// Pericles: how directly this civilization contests the city-states he
    /// courts. Only city-states he has actually invested in count.
    fn city_state_rivalry(&self, observer: usize, subject: usize) -> f64 {
        let minors: Vec<usize> = self
            .players
            .iter()
            .filter(|player| player.is_city_state() && player.alive)
            .map(|player| player.id)
            .collect();
        let mut contested: f64 = 0.0;
        let mut courted: f64 = 0.0;
        for minor in minors {
            if self.envoys_at(observer, minor) <= 0 {
                continue;
            }
            courted += 1.0;
            if self.envoys_at(subject, minor) > 0 {
                contested += 1.0;
            }
            if self.suzerain_of(minor) == Some(subject) {
                contested += 1.0;
            }
        }
        if courted == 0.0 {
            return 0.0;
        }
        (contested / courted).min(1.0)
    }

    /// Tomyris: friendship counts for a great deal, and a reputation for
    /// treachery — grievances held against them by anyone at all — counts
    /// heavily against.
    fn trustworthiness(&self, observer: usize, subject: usize) -> f64 {
        let mut score: f64 = 0.0;
        if self.are_friends(observer, subject) || self.are_allied(observer, subject) {
            score += 1.0;
        }
        let held_against_them: f64 = self
            .players
            .iter()
            .filter(|player| !player.is_barbarian && player.id != subject)
            .map(|player| player.grievances.get(&subject).copied().unwrap_or(0.0))
            .sum();
        score -= (held_against_them / 200.0).min(2.0);
        score.clamp(-1.0, 1.0)
    }

    fn relational_agenda_measure(measure: &str) -> bool {
        matches!(
            measure,
            "city_state_rivalry" | "loyalty_to_friends" | "shared_luxuries" | "trustworthiness"
        )
    }

    /// Announce agenda stances that have changed since last turn. A leader
    /// says nothing while merely indifferent, which keeps the log to the
    /// moments a relationship actually turned.
    fn process_agendas(&mut self) {
        const THRESHOLD: f64 = 15.0;
        let majors: Vec<usize> = self
            .players
            .iter()
            .filter(|player| player.alive && player.is_major())
            .map(|player| player.id)
            .collect();
        // Comparative agendas read the same empire metric for every
        // observer/subject pair. Snapshot each distinct metric once, then
        // reproduce the original peer-order sum for each possible subject.
        // Without this, 100 civilizations turn four cheap empire scans into
        // roughly a million full-world scans at every round boundary.
        let comparative_measures: BTreeSet<String> = majors
            .iter()
            .filter_map(|observer| self.agenda_of(*observer))
            .map(|agenda| agenda.measure.clone())
            .filter(|measure| !Self::relational_agenda_measure(measure))
            .collect();
        let mut comparative_raw: BTreeMap<(String, usize), f64> = BTreeMap::new();
        for measure in comparative_measures {
            let values: Vec<(usize, f64)> = majors
                .iter()
                .map(|subject| (*subject, self.agenda_measure(*subject, &measure)))
                .collect();
            for (subject, value) in &values {
                let peers: Vec<f64> = values
                    .iter()
                    .filter(|(other, _)| other != subject)
                    .map(|(_, value)| *value)
                    .collect();
                if peers.is_empty() {
                    continue;
                }
                let reference = peers.iter().sum::<f64>() / peers.len() as f64;
                comparative_raw.insert(
                    (measure.clone(), *subject),
                    (*value - reference) / reference.max(1.0),
                );
            }
        }

        for observer in majors.iter().copied() {
            let Some(agenda) = self.agenda_of(observer) else {
                continue;
            };
            let agenda_name = agenda.name.clone();
            let measure = agenda.measure.clone();
            let direction = if agenda.approves_of == "less" {
                -1.0
            } else {
                1.0
            };
            for subject in majors.iter().copied() {
                if subject == observer {
                    continue;
                }
                let raw = match measure.as_str() {
                    "city_state_rivalry" => self.city_state_rivalry(observer, subject),
                    "loyalty_to_friends" => self.loyalty_to_friends(observer, subject),
                    "shared_luxuries" => self.shared_luxuries(observer, subject),
                    "trustworthiness" => self.trustworthiness(observer, subject),
                    _ => comparative_raw
                        .get(&(measure.clone(), subject))
                        .copied()
                        .unwrap_or(0.0),
                };
                let opinion = (direction * raw * 30.0).clamp(-30.0, 30.0);
                let stance = if opinion >= THRESHOLD {
                    1_i8
                } else if opinion <= -THRESHOLD {
                    -1
                } else {
                    0
                };
                let previous = self.players[observer]
                    .agenda_view
                    .get(&subject)
                    .copied()
                    .unwrap_or(0);
                if stance == previous {
                    continue;
                }
                self.players[observer].agenda_view.insert(subject, stance);
                let observer_civ = self.civ_name(observer);
                let subject_civ = self.civ_name(subject);
                let message = match stance {
                    1 => format!("{observer_civ} approves of {subject_civ} ({agenda_name})"),
                    -1 => format!("{observer_civ} disapproves of {subject_civ} ({agenda_name})"),
                    _ => format!("{observer_civ}'s view of {subject_civ} has cooled"),
                };
                self.note(subject, "Diplomacy", message.clone(), None);
                self.note(observer, "Diplomacy", message, None);
            }
        }
    }

    // --------------------------------------------------------------- events

    /// Record something that happened to `pid`. Silently ignores minor and
    /// barbarian seats, which nobody observes.
    pub(crate) fn note(
        &mut self,
        pid: usize,
        category: &str,
        text: impl Into<String>,
        pos: Option<Pos>,
    ) {
        debug_assert!(
            EVENT_CATEGORIES.contains(&category),
            "{category} is not one of the event categories the browser's log filter groups"
        );
        if self
            .players
            .get(pid)
            .is_none_or(|player| !player.is_major())
        {
            return;
        }
        let text = self.attributed(pid, text.into());
        // Use the same date as the result screen when a world update or
        // the score tiebreak decides the game at the final turn boundary.
        let turn = self.reported_turn();
        self.chronicle.events.push(Event {
            turn,
            player: pid,
            category: category.to_string(),
            text,
            pos,
            important: false,
        });
        if self.chronicle.events.len() > EVENT_LIMIT {
            let excess = self.chronicle.events.len() - EVENT_LIMIT;
            self.chronicle.events.drain(..excess);
        }
    }

    /// Record something that must not be missed.
    ///
    /// The log is a stream, and a stream at Lightning pace scrolls a routine
    /// notice past a reader in well under a second. Category alone cannot say
    /// which entries deserve to be held: a nuclear detonation and a unit
    /// upgrade are both `War`. This marks the handful that are, and every
    /// surface reading the log — a browser panel, an agent's observation —
    /// gets the same answer about which those are.
    pub(crate) fn note_important(
        &mut self,
        pid: usize,
        category: &str,
        text: impl Into<String>,
        pos: Option<Pos>,
    ) {
        // `note` drops minor and barbarian seats, so marking the last entry
        // blind would promote whatever unrelated event happened to precede it.
        let before = self.chronicle.events.len();
        self.note(pid, category, text, pos);
        if self.chronicle.events.len() != before {
            if let Some(event) = self.chronicle.events.last_mut() {
                event.important = true;
            }
        }
    }

    /// A log entry names its civilization first. Read on its own — in a
    /// spectator's mixed stream, or by an agent reasoning over its tail — an
    /// entry that opens with a verb is an event without an author, and the
    /// spectate view rotates the observed seat between frames, so "Founded
    /// Antium" belongs to nobody in particular. Messages a call site already
    /// wrote from the actor's side (war, peace, diplomacy, a captured city)
    /// name a civilization themselves and reach both parties unchanged.
    fn attributed(&self, pid: usize, text: String) -> String {
        if self
            .players
            .iter()
            .any(|player| !player.civ.is_empty() && text.starts_with(&player.civ))
        {
            return text;
        }
        format!("{} {}", self.civ_name(pid), text)
    }

    fn civ_name(&self, pid: usize) -> String {
        self.players
            .get(pid)
            .map(|player| player.civ.clone())
            .unwrap_or_else(|| "Someone".to_string())
    }

    /// The events one civilization can see, oldest first.
    pub fn events_for(&self, pid: usize) -> Vec<&Event> {
        self.chronicle
            .events
            .iter()
            .filter(|e| e.player == pid)
            .collect()
    }

    #[inline]
    pub fn city_at(&self, pos: Pos) -> Option<u32> {
        self.city_by_pos.get(&self.map.tiles, pos)
    }

    #[inline]
    /// `fold`, a pure function of the units (every unit but `skip`'s, or
    /// every unit), kept from one call to the next while no unit is written.
    ///
    /// Every route that writes a unit moves the roster's version (see
    /// `Units::mark_mutated`), the version is never reset within one game, and
    /// a clone keeps nothing (`QueryCache::clone`), so an equal version on the
    /// same game is an unchanged roster.
    pub(crate) fn units_fold_kept(&self, skip: Option<usize>, fold: impl FnOnce() -> u64) -> u64 {
        let version = self.units.vision_epoch();
        let kept = &self.query_memo.units_fold;
        if let Some((at, for_skip, value)) = kept.get() {
            if at == version && for_skip == skip {
                return value;
            }
        }
        let value = fold();
        kept.set(Some((version, skip, value)));
        value
    }

    #[inline]
    pub fn unit_ids_at(&self, pos: Pos) -> &[u32] {
        self.occ.get(&self.map.tiles, pos)
    }

    /// Prefer [`unit_ids_at`](Self::unit_ids_at) at a read-only call site — it
    /// borrows the occupancy list instead of copying it into a fresh `Vec`.
    pub fn units_at(&self, pos: Pos) -> Vec<u32> {
        self.unit_ids_at(pos).to_vec()
    }

    /// This player's unit ids in stable ascending order.
    ///
    /// The roster is a `BTreeMap` keyed by id.  Keep that order through the
    /// read memo too: callers use the first few qualifying units as a
    /// deterministic bounded roster.
    #[inline]
    pub fn player_unit_ids(&self, pid: usize) -> Vec<u32> {
        self.units.ids_for_owner(pid)
    }

    fn territory_access_stable_stamp(&self, n: usize) -> TerritoryAccessStamp {
        let mut deals_sig = self.active_trade_deals.len() as u64;
        for deal in &self.active_trade_deals {
            if deal.ends > self.turn && (deal.offer.open_borders || deal.request.open_borders) {
                let packed = (u64::from(deal.ends) << 34)
                    | ((deal.from as u64 & 0xFFFF) << 18)
                    | ((deal.to as u64 & 0xFFFF) << 2)
                    | (u64::from(deal.offer.open_borders) << 1)
                    | u64::from(deal.request.open_borders);
                deals_sig = deals_sig
                    .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    .wrapping_add(packed);
            }
        }
        TerritoryAccessStamp {
            players_epoch: self.players.epoch_beyond_sight(),
            cities_gen: self.cities.generation(),
            turn: self.turn,
            n_players: n,
            deals_sig,
            rules_ptr: Arc::as_ptr(&self.rules) as usize,
        }
    }

    #[inline]
    fn mover_policy_sig(&self, mover: usize) -> u64 {
        let policies = &self.players[mover].policies;
        let mut sig = policies.len() as u64;
        for &p in policies {
            sig = sig
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(u64::from(p.id()).wrapping_add(1));
        }
        sig
    }

    fn unit_territory_access(&self, unit: &Unit) -> Arc<Vec<bool>> {
        let mover = unit.owner;
        let key = (mover, self.unit_territory_access_class(unit));
        if let Some(access) = self
            .query_memo
            .unit_territory_access
            .borrow()
            .as_ref()
            .and_then(|memo| memo.get(&key))
        {
            return access.clone();
        }
        let n = self.players.len();
        let use_stable = key.1 == 0
            && mover < n
            && !self.query_memo.policy_reads_on.get()
            && Arc::strong_count(&self.rules) > 1;
        let stable_key = use_stable.then(|| {
            (
                self.territory_access_stable_stamp(n),
                self.mover_policy_sig(mover),
            )
        });
        if let Some((stamp, policy_sig)) = stable_key {
            if let Some(cached) = self
                .query_memo
                .unit_territory_access_stable
                .borrow()
                .as_ref()
            {
                if cached.stamp == stamp {
                    if let Some(Some((psig, access))) = cached.by_mover.get(mover) {
                        if *psig == policy_sig {
                            let hit = Arc::clone(access);
                            #[cfg(debug_assertions)]
                            for (owner, &ok) in hit.iter().enumerate() {
                                debug_assert_eq!(ok, self.unit_has_territory_access(unit, owner));
                            }
                            if let Some(memo) =
                                self.query_memo.unit_territory_access.borrow_mut().as_mut()
                            {
                                memo.insert(key, Arc::clone(&hit));
                            }
                            return hit;
                        }
                    }
                }
            }
        }
        let access: Arc<Vec<bool>> = match key.1 {
            // Non-Rock-Band units that ignore closed borders can enter every
            // player's territory unconditionally.
            1 => {
                thread_local! {
                    static ALL_TRUE_ACCESS: std::cell::RefCell<Option<Arc<Vec<bool>>>> =
                        const { std::cell::RefCell::new(None) };
                }
                ALL_TRUE_ACCESS.with(|cell| {
                    let mut guard = cell.borrow_mut();
                    if let Some(cached) = guard.as_ref() {
                        if cached.len() == n {
                            return Arc::clone(cached);
                        }
                    }
                    let built = Arc::new(vec![true; n]);
                    *guard = Some(Arc::clone(&built));
                    built
                })
            }
            2 => Arc::new(
                (0..n)
                    .map(|owner| owner == mover || !self.bars_foreign_rock_bands(owner, mover))
                    .collect(),
            ),
            _ => {
                let war_mask = self.war_mask_for(mover);
                let mover_player = &self.players[mover];
                let mover_team = mover_player.team;
                let has_alliances = !mover_player.alliances.is_empty();
                let mut open_cs_borders: Option<bool> = None;
                // Pre-scan active open-borders trade deals once into a bitmask
                // (when n <= 64) instead of scanning all deals once per player.
                let use_deal_mask = n <= 64;
                let mut deal_open_mask = 0u64;
                if use_deal_mask && !self.active_trade_deals.is_empty() {
                    for deal in &self.active_trade_deals {
                        if deal.ends <= self.turn {
                            continue;
                        }
                        if deal.to == mover && deal.offer.open_borders && deal.from < n {
                            deal_open_mask |= 1u64 << deal.from;
                        }
                        if deal.from == mover && deal.request.open_borders && deal.to < n {
                            deal_open_mask |= 1u64 << deal.to;
                        }
                    }
                }
                let mut out = Vec::with_capacity(n);
                for owner in 0..n {
                    let allowed = owner == mover
                        || match war_mask {
                            Some(mask) => (mask & (1u64 << owner)) != 0,
                            None => self.is_at_war(mover, owner),
                        }
                        || (use_deal_mask && (deal_open_mask & (1u64 << owner)) != 0)
                        || (mover_team.is_some() && mover_team == self.players[owner].team)
                        || !self.enforces_borders(owner)
                        || (has_alliances
                            && mover_player
                                .alliances
                                .get(&owner)
                                .is_some_and(|alliance| alliance.ends > self.turn))
                        || (!self.players[owner].open_borders_until.is_empty()
                            && self.players[owner]
                                .open_borders_until
                                .get(&mover)
                                .is_some_and(|until| *until > self.turn))
                        || (self.players[owner].is_minor
                            && (self.suzerain_of(owner) == Some(mover)
                                || *open_cs_borders.get_or_insert_with(|| {
                                    self.policy_effect(
                                        mover,
                                        crate::name!("open_city_state_borders"),
                                    ) > 0.0
                                        || self.has_ability(mover, "casa_da_india")
                                })))
                        || (!use_deal_mask
                            && self.active_trade_deals.iter().any(|deal| {
                                deal.ends > self.turn
                                    && ((deal.from == owner
                                        && deal.to == mover
                                        && deal.offer.open_borders)
                                        || (deal.to == owner
                                            && deal.from == mover
                                            && deal.request.open_borders))
                            }));
                    out.push(allowed);
                }
                Arc::new(out)
            }
        };
        #[cfg(debug_assertions)]
        for (owner, &ok) in access.iter().enumerate() {
            debug_assert_eq!(ok, self.unit_has_territory_access(unit, owner));
        }
        if let Some((stamp, policy_sig)) = stable_key {
            let mut slot = self.query_memo.unit_territory_access_stable.borrow_mut();
            let entry = match slot.as_mut() {
                Some(existing) if existing.stamp == stamp => existing,
                _ => {
                    *slot = Some(TerritoryAccessStable {
                        stamp,
                        by_mover: vec![None; n],
                    });
                    slot.as_mut().unwrap()
                }
            };
            entry.by_mover[mover] = Some((policy_sig, Arc::clone(&access)));
        }
        if let Some(memo) = self.query_memo.unit_territory_access.borrow_mut().as_mut() {
            memo.insert(key, access.clone());
        }
        access
    }

    #[inline]
    pub fn player_city_ids(&self, pid: usize) -> Vec<u32> {
        self.cities.ids_for_owner(pid)
    }

    /// Whether `viewer` has made contact with `other` and may therefore be
    /// told anything at all about them.
    ///
    /// Civilization VI keeps an unmet empire off every panel it would
    /// otherwise appear on — the diplomacy ribbon, the victory tracker, the
    /// score list — and this is the one question all of those ask. A seat
    /// always knows itself and its pre-game team; barbarians and Free Cities
    /// are not diplomatic powers and are never withheld.
    pub fn has_met(&self, viewer: usize, other: usize) -> bool {
        if viewer == other || self.same_team(viewer, other) {
            return true;
        }
        match self.players.get(other) {
            None => true,
            Some(player) if player.is_barbarian || player.is_free_city => true,
            Some(_) => self
                .players
                .get(viewer)
                .is_some_and(|player| player.met.contains(&other)),
        }
    }

    /// Pre-game teams are permanent. `None` means an ordinary free-for-all
    /// seat, not an implicit one-player team.
    #[inline]
    pub fn same_team(&self, first: usize, second: usize) -> bool {
        first != second
            && self
                .players
                .get(first)
                .and_then(|player| player.team)
                .is_some_and(|team| {
                    self.players
                        .get(second)
                        .is_some_and(|player| player.team == Some(team))
                })
    }

    /// Whether a win by `second` is a win for `first`: the same pre-game
    /// team, or two CIVVIS seats of one hotseat table. The table counts any
    /// CIVVIS seat's victory as ours (`tools/civ6_hotseat.py`), and the
    /// mirror marks the other CIVVIS seats in
    /// [`Game::observed_fellow_seats`] (our own seat is 0). For readers that
    /// ask who is a threat to win; every rule of the game still asks
    /// [`Game::same_team`]. Exactly `same_team` with the set empty.
    #[inline]
    pub fn shares_the_win(&self, first: usize, second: usize) -> bool {
        self.same_team(first, second)
            || (first != second
                && (first == 0 || self.observed_fellow_seats.contains(&first))
                && (second == 0 || self.observed_fellow_seats.contains(&second))
                && !self.observed_fellow_seats.is_empty())
    }

    /// Every major seat which shares `pid`'s explicit team. Free-for-all
    /// players form a singleton for calculations that aggregate by side.
    pub fn team_members(&self, pid: usize) -> Vec<usize> {
        let Some(player) = self.players.get(pid) else {
            return Vec::new();
        };
        let Some(team) = player.team else {
            return vec![pid];
        };
        self.players
            .iter()
            .filter(|member| member.is_major() && member.team == Some(team))
            .map(|member| member.id)
            .collect()
    }

    /// All seats credited with the terminal result. The triggering
    /// civilization remains `winner` for save compatibility and narration.
    pub fn winning_players(&self) -> Vec<usize> {
        self.winner
            .map(|winner| self.team_members(winner))
            .unwrap_or_default()
    }

    /// Bitmask of players `0..players.len()` currently at war with `owner`
    /// (when `players.len() <= 64`), cached for the active `QueryMemo` scope so
    /// repeated ZOC, movement, and combat checks share one single-cycle lookup.
    #[inline]
    pub(super) fn war_mask_cached(&self, owner: usize) -> Option<u64> {
        let n = self.players.len();
        if n > 64 || owner >= n {
            return None;
        }
        if let Some((cached, mask)) = self.query_memo.war_mask_last.get() {
            if cached == owner {
                return Some(mask);
            }
        }
        let mask = self.war_mask_for(owner)?;
        if self.query_memo.memo_active.get() != 0 {
            self.query_memo.war_mask_last.set(Some((owner, mask)));
        }
        Some(mask)
    }

    /// Whether `pid` is at war with a living major civilization. A war with a
    /// city-state, the Barbarians or the Free Cities does not count.
    pub fn at_war_with_a_major(&self, pid: usize) -> bool {
        self.players
            .iter()
            .any(|other| other.alive && other.is_major() && self.is_at_war(pid, other.id))
    }

    #[inline]
    pub fn is_at_war(&self, a: usize, b: usize) -> bool {
        if a == b {
            return false;
        }
        if let Some((cached, mask)) = self.query_memo.war_mask_last.get() {
            let n = self.players.len();
            if cached == a && b < n {
                return (mask & (1u64 << b)) != 0;
            }
            if cached == b && a < n {
                return (mask & (1u64 << a)) != 0;
            }
        }
        self.is_at_war_uncached(a, b)
    }

    #[inline]
    fn is_at_war_uncached(&self, a: usize, b: usize) -> bool {
        if a == b {
            return false;
        }
        let pa = self.players.get(a);
        let pb = self.players.get(b);
        if let (Some(pa), Some(pb)) = (pa, pb) {
            if pa.team.is_some() && pa.team == pb.team {
                return false;
            }
            if self.barb_pid == Some(a) || self.barb_pid == Some(b) {
                return true;
            }
            if pa.is_free_city || pb.is_free_city || self.is_arena() {
                return true;
            }
            if self.plays_to_the_last_civ() && self.major_diplomatic_counterpart(a, b) {
                return true;
            }
            if self.at_war.is_empty() {
                return false;
            }
            if self.at_war.contains(&pair(a, b)) {
                return true;
            }
            let a_client = pa.is_city_state();
            let b_client = pb.is_city_state();
            if !a_client && !b_client {
                return false;
            }
            return self.is_at_war_via_suzerain(a, b);
        }
        if self.is_arena() {
            return true;
        }
        if self.plays_to_the_last_civ() && self.major_diplomatic_counterpart(a, b) {
            return true;
        }
        if pa.is_some_and(|player| player.is_free_city)
            || pb.is_some_and(|player| player.is_free_city)
        {
            return true;
        }
        if self.barb_pid == Some(a) || self.barb_pid == Some(b) {
            return true;
        }
        if self.at_war.is_empty() {
            return false;
        }
        if self.at_war.contains(&pair(a, b)) {
            return true;
        }
        let a_client = pa.is_some_and(|seat| seat.is_city_state());
        let b_client = pb.is_some_and(|seat| seat.is_city_state());
        if !a_client && !b_client {
            return false;
        }
        self.is_at_war_via_suzerain(a, b)
    }

    #[cold]
    #[inline(never)]
    fn is_at_war_via_suzerain(&self, a: usize, b: usize) -> bool {
        if self.at_war.is_empty() {
            return false;
        }
        // A city-state follows its Suzerain into wars and peace. Keep the
        // explicit relation set between the declaring civilizations, then
        // derive city-state participation so it changes immediately when
        // suzerainty changes without leaving stale war pairs behind.
        let controller = |player: usize| {
            self.players
                .get(player)
                .filter(|candidate| candidate.is_city_state())
                .and_then(|_| self.suzerain_of(player))
                .unwrap_or(player)
        };
        let a_controller = controller(a);
        let b_controller = controller(b);
        a_controller != b_controller
            && (a_controller != a || b_controller != b)
            && self.at_war.contains(&pair(a_controller, b_controller))
    }

    /// Whether two empires are at war: the engine's own relation, or — on a
    /// mirrored seat, whose `at_war` carries only our own wars — the host's
    /// report of a war between two met rivals ([`Game::observed_rival_wars`]).
    #[inline]
    pub fn rivals_at_war(&self, a: usize, b: usize) -> bool {
        self.is_at_war(a, b) || (a != b && self.observed_rival_wars.contains(&(a.min(b), a.max(b))))
    }

    /// Is this tile contaminated right now?
    #[inline]
    pub fn fallout_at(&self, pos: Pos) -> bool {
        self.map
            .get(pos)
            .is_some_and(|tile| tile.fallout_until > self.turn)
    }

    /// Stock Gold price of a plot whose ring base is `base` (50 through ring
    /// two, 75 in ring three). Civ VI uses the farther-advanced research tree,
    /// truncates it to a whole percent, applies its 1x-5x progression, scales
    /// for game speed, rounds down to 5 Gold, and only then applies Land
    /// Surveyors/Expropriation. That order is observable on Marathon, where a
    /// 20% discount leaves prices divisible by four rather than five.
    pub fn tile_purchase_cost(&self, pid: usize, base: f64) -> f64 {
        let progressed = base * (1.0 + 4.0 * self.game_progress_ratio(pid));
        let speed_scaled = self.game_speed.scale(progressed);
        let rounded = (speed_scaled / 5.0 + 1e-9).floor() * 5.0;
        let discount = self
            .policy_effect(pid, crate::name!("tile_purchase_discount_pct"))
            .clamp(0.0, 100.0);
        rounded * (1.0 - discount / 100.0)
    }

    /// The observed native price for annexing `pos` to `cid`, or the ordinary
    /// connected, three-ring model price when no native menu was supplied.
    /// A present native menu authorizes only its quoted plots. Ownership and
    /// exploration checks apply in both cases.
    pub fn plot_purchase_cost(&self, pid: usize, cid: u32, pos: Pos) -> Option<f64> {
        let city = self.cities.get(&cid)?;
        let tile = self.map.get(pos)?;
        if city.owner != pid
            // `CanAnnexTilesWithGold` is a full-civilization privilege.
            || !self.annexes_tiles_with_own_yields(pid)
            || tile.owner_city.is_some()
            || !self.players.get(pid)?.explored.contains(&pos)
        {
            return None;
        }
        if let Some(quotes) = self.host_plot_purchases.get(&cid) {
            let mut matches = quotes.iter().filter(|quote| quote.pos == pos);
            let quote = matches.next()?;
            return (matches.next().is_none() && quote.gold.is_finite() && quote.gold >= 0.0)
                .then_some(quote.gold);
        }
        if !self
            .nbrs(pos)
            .into_iter()
            .any(|neighbor| self.map.tiles[&neighbor].owner_city == Some(cid))
        {
            return None;
        }
        let base = match self.wdist(city.pos, pos) {
            // Ring one is normally granted on foundation. It can become
            // neutral after a neighboring city is razed, and then uses the
            // same base price as ring two.
            1 | 2 => 50.0,
            3 => 75.0,
            _ => return None,
        };
        Some(self.tile_purchase_cost(pid, base))
    }

    /// Sum global abilities from every researched technology and civic.
    ///
    /// ★★ KEPT FOR THE MEMO SCOPE. The answer reads nothing but the ruleset
    /// and this seat's technologies and civics, and an open scope holds the
    /// game borrowed, so neither can change under it. One site game asked
    /// this 1.5% of its time, mostly the same few effects of the same seat
    /// from every tile of every city.
    ///
    /// Interned keys reach the sources by slot, including on memo hits.
    /// The same index accepts dynamic modifier keys by their text.
    #[inline]
    pub fn tree_effect(&self, pid: usize, effect: impl crate::specmap::SpecKey) -> f64 {
        match self.rules.tree_effects.get_key_value(effect) {
            Some((name, sources)) => {
                #[cfg(not(test))]
                if sources.all_in_mask {
                    if let Some((tb, cb)) = self.player_tech_civic_bits(pid) {
                        let tm = tb & sources.tech_mask;
                        let cm = cb & sources.civic_mask;
                        if tm == 0 && cm == 0 {
                            return -0.0;
                        }
                        let mut total = -0.0;
                        if tm != 0 {
                            for &(bit, value) in &sources.tech_bits {
                                if (tm & (1u128 << bit)) != 0 {
                                    total += value;
                                }
                            }
                        }
                        if cm != 0 {
                            for &(bit, value) in &sources.civic_bits {
                                if (cm & (1u128 << bit)) != 0 {
                                    total += value;
                                }
                            }
                        }
                        return total;
                    }
                }
                crate::game::remembered(&self.query_memo.tree_effects, (pid, name.id()), || {
                    self.tree_effect_from(pid, Some(sources))
                })
            }
            None => self.tree_effect_from(pid, None),
        }
    }

    fn tree_effect_from(
        &self,
        pid: usize,
        sources: Option<&crate::rules::TreeEffectSources>,
    ) -> f64 {
        let Some(sources) = sources else {
            // Match `std::iter::empty::<f64>().sum()`, which returns `-0.0`.
            return -0.0;
        };
        let bits = self.player_tech_civic_bits(pid);
        if let Some((tb, cb)) = bits {
            if sources.all_in_mask {
                let tm = tb & sources.tech_mask;
                let cm = cb & sources.civic_mask;
                if tm == 0 && cm == 0 {
                    return -0.0;
                }
                let mut total = -0.0;
                if tm != 0 {
                    for &(bit, value) in &sources.tech_bits {
                        if (tm & (1u128 << bit)) != 0 {
                            total += value;
                        }
                    }
                }
                if cm != 0 {
                    for &(bit, value) in &sources.civic_bits {
                        if (cm & (1u128 << bit)) != 0 {
                            total += value;
                        }
                    }
                }
                return total;
            }
        }
        // Node lists are in tree order, so this adds the same values in the
        // same sequence as walking the player's own trees did, starting from
        // `-0.0` to match `Iterator::sum::<f64>()`.
        let mut total = -0.0;
        for &(node, value) in &sources.techs {
            if self.has_tech_with_bits(pid, bits, node) {
                total += value;
            }
        }
        for &(node, value) in &sources.civics {
            if self.has_civic_with_bits(pid, bits, node) {
                total += value;
            }
        }
        total
    }

    fn city_has_established_governor(&self, pid: usize, cid: u32) -> bool {
        self.players[pid]
            .governor_roster
            .iter()
            .any(|(governor, state)| {
                self.established_roster_governor(pid, *governor, state) == Some(cid)
            })
    }

    pub(crate) fn process_spies(&mut self, pid: usize) {
        if self.spies.is_empty() {
            return;
        }
        let mut stack_ids = [0u32; 8];
        let mut stack_len = 0usize;
        let mut overflow_ids: Vec<u32> = Vec::new();
        for spy in self.spies.values() {
            if spy.owner == pid {
                if stack_len < stack_ids.len() {
                    stack_ids[stack_len] = spy.id;
                    stack_len += 1;
                } else {
                    overflow_ids.push(spy.id);
                }
            }
        }
        if stack_len == 0 {
            return;
        }
        for spy_id in stack_ids[..stack_len].iter().copied().chain(overflow_ids) {
            let Some((sources_until, should_resolve)) = self.spies.get(&spy_id).map(|spy| {
                (
                    spy.sources_until,
                    spy.captured_by.is_none()
                        && spy
                            .mission
                            .as_ref()
                            .is_some_and(|mission| mission.ends <= self.turn),
                )
            }) else {
                continue;
            };
            if sources_until <= self.turn {
                let spy = self.spies.get_mut(&spy_id).unwrap();
                spy.sources_city = None;
                spy.sources_until = 0;
            }
            if should_resolve {
                self.resolve_spy_mission(spy_id);
            }
        }
    }

    /// Whether this seat is one of the official Civilization VI identities
    /// entitled to the ruleset's unique content.  Historical and Today roster
    /// entries are deliberately neutral even where an older rules row happens
    /// to share their civilization name.
    #[inline]
    pub fn uses_civ6_content(&self, pid: usize) -> bool {
        self.with_player_fast(pid, |entry| entry.uses_civ6)
            .unwrap_or(false)
    }

    /// Whether this player may use content marked unique to `civilization`.
    #[inline]
    pub fn owns_civ_unique(&self, pid: usize, civilization: &str) -> bool {
        // The name first: it is one comparison and almost always false,
        // whereas the roster boundary is a table lookup. Both are pure, so
        // the order changes only what is paid, never the answer.
        self.players
            .get(pid)
            .is_some_and(|player| player.civ == civilization)
            && self.uses_civ6_content(pid)
    }

    /// Taxis belongs to Byzantium, but Porphyrogennetos and the Tagma
    /// belong to Basil. Keep the historical simulator's Basil rules where
    /// no native leader was observed, and trust an explicit host identity.
    pub(crate) fn byzantium_uses_basil_kit(&self, pid: usize) -> bool {
        self.has_ability(pid, "taxis")
            && self
                .observed_leader_types
                .get(&pid)
                .is_none_or(|leader| leader == "LEADER_BASIL")
    }

    /// The unique unit this seat's civilization has but its leader does not, after
    /// the unit it would replace: `(knight, tagma)` for Theodora.
    ///
    /// `None` for every seat whose host leader is unknown, as in a simulated game,
    /// except the Byzantine ones [`Self::byzantium_uses_basil_kit`] speaks for.
    pub(crate) fn withheld_leader_unit(&self, pid: usize) -> Option<(Name, Name)> {
        let player = self.players.get(pid)?;
        if self.observed_leader_types.is_empty() && player.civ != "Byzantium" {
            return None;
        }
        let row = LEADER_UNITS.iter().find(|row| player.civ == row.civ)?;
        if !self.uses_civ6_content(pid) {
            return None;
        }
        let fields_it = if row.civ == "Byzantium" {
            self.byzantium_uses_basil_kit(pid)
        } else {
            self.observed_leader_types
                .get(&pid)
                .is_none_or(|leader| row.leaders.contains(&leader.as_str()))
        };
        (!fields_it).then(|| (Name::new(row.replaces), Name::new(row.unit)))
    }

    fn compute_tech_civic_bits_and_era(&self, player: &Player) -> (usize, u128, u128) {
        with_tech_civic_era_table(&self.rules, |eras| {
            let mut era = 0usize;
            let mut tech_bits = 0u128;
            for &tech in &player.techs {
                if let Some(idx) = self.rules.techs.position_of(tech) {
                    if let Some(&e) = eras.tech_era.get(idx) {
                        era = era.max(e as usize);
                    }
                    if idx < 128 {
                        tech_bits |= 1u128 << idx;
                    }
                }
            }
            let mut civic_bits = 0u128;
            for &civic in &player.civics {
                if let Some(idx) = self.rules.civics.position_of(civic) {
                    if let Some(&e) = eras.civic_era.get(idx) {
                        era = era.max(e as usize);
                    }
                    if idx < 128 {
                        civic_bits |= 1u128 << idx;
                    }
                }
            }
            (era, tech_bits, civic_bits)
        })
    }

    fn build_player_fast_entry(&self, pid: usize, epoch: u64) -> PlayerFastEntry {
        let player = &self.players[pid];
        let civ_idx = self.rules.civs.position_str(player.civ.as_str());
        let uses_civ6 = player.is_major() && leader_roster::uses_civ6_mechanics(&player.civ);
        let pantheon_idx = player
            .pantheon
            .as_deref()
            .and_then(|belief| self.rules.beliefs.pantheon.position_str(belief));
        let gov_idx = player
            .government
            .as_deref()
            .and_then(|gov| self.rules.governments.position_str(gov));
        let (era, tech_bits, civic_bits) = self.compute_tech_civic_bits_and_era(player);
        PlayerFastEntry {
            epoch,
            rules: Arc::clone(&self.rules),
            civ: player.civ.clone(),
            is_minor: player.is_minor,
            is_barbarian: player.is_barbarian,
            pantheon: player.pantheon.clone(),
            government: player.government.clone(),
            civ_idx,
            uses_civ6,
            pantheon_idx,
            gov_idx,
            era,
            tech_bits,
            civic_bits,
            techs_snapshot: player.techs.iter().copied().collect(),
            civics_snapshot: player.civics.iter().copied().collect(),
            policies_snapshot: Vec::new(),
            policy_key_mask: 0,
            policy_totals: None,
        }
    }

    fn refresh_player_fast_entry(&self, pid: usize, epoch: u64, entry: &mut PlayerFastEntry) {
        let player = &self.players[pid];
        if entry.civ != player.civ
            || entry.is_minor != player.is_minor
            || entry.is_barbarian != player.is_barbarian
        {
            entry.civ.clone_from(&player.civ);
            entry.is_minor = player.is_minor;
            entry.is_barbarian = player.is_barbarian;
            entry.civ_idx = self.rules.civs.position_str(player.civ.as_str());
            entry.uses_civ6 = player.is_major() && leader_roster::uses_civ6_mechanics(&player.civ);
        }
        if entry.pantheon != player.pantheon {
            entry.pantheon.clone_from(&player.pantheon);
            entry.pantheon_idx = player
                .pantheon
                .as_deref()
                .and_then(|belief| self.rules.beliefs.pantheon.position_str(belief));
        }
        if entry.government != player.government {
            entry.government.clone_from(&player.government);
            entry.gov_idx = player
                .government
                .as_deref()
                .and_then(|gov| self.rules.governments.position_str(gov));
        }
        if entry.policy_totals.is_some()
            && (entry.policies_snapshot.len() != player.policies.len()
                || !entry.policies_snapshot.iter().eq(player.policies.iter()))
        {
            entry.policy_totals = None;
            entry.policy_key_mask = 0;
        }
        if entry.techs_snapshot.len() != player.techs.len()
            || entry.civics_snapshot.len() != player.civics.len()
            || !entry.techs_snapshot.iter().eq(player.techs.iter())
            || !entry.civics_snapshot.iter().eq(player.civics.iter())
        {
            let (era, tech_bits, civic_bits) = self.compute_tech_civic_bits_and_era(player);
            entry.era = era;
            entry.tech_bits = tech_bits;
            entry.civic_bits = civic_bits;
            entry.techs_snapshot.clear();
            entry.techs_snapshot.extend(player.techs.iter().copied());
            entry.civics_snapshot.clear();
            entry.civics_snapshot.extend(player.civics.iter().copied());
        }
        entry.epoch = epoch;
    }

    /// Snapshot the `shared_reads`-guarded `QueryCache` maps from an active
    /// `QueryMemo` right after the empire-shared pre-warm completes.
    pub(crate) fn snapshot_policy_memo_shared(&self) -> PolicyMemoShared {
        let memo = &self.query_memo;
        PolicyMemoShared {
            lux_alloc: memo.lux_alloc.borrow().clone().unwrap_or_default(),
            powered: memo.powered.borrow().clone().unwrap_or_default(),
            regional: memo.regional.borrow().clone().unwrap_or_default(),
            amenities: memo.amenities.borrow().clone().unwrap_or_default(),
        }
    }

    /// Take the strictly policy-independent `QueryCache` maps out of an active
    /// `QueryMemo` before it drops so subsequent candidate counterfactuals can
    /// reuse them without cloning.
    pub(crate) fn take_policy_memo_reusable(&self) -> PolicyMemoReusable {
        let memo = &self.query_memo;
        PolicyMemoReusable {
            appeal: memo
                .appeal
                .borrow_mut()
                .as_mut()
                .map(std::mem::take)
                .unwrap_or_default(),
            lux_names: memo
                .lux_names
                .borrow_mut()
                .as_mut()
                .map(std::mem::take)
                .unwrap_or_default(),
            national_parks: memo
                .national_parks
                .borrow_mut()
                .as_mut()
                .map(std::mem::take)
                .unwrap_or_default(),
            regional_slots: memo
                .regional_slots
                .borrow_mut()
                .as_mut()
                .map(std::mem::take)
                .unwrap_or_default(),
            wonder_effects: memo
                .wonder_effects
                .borrow_mut()
                .as_mut()
                .map(std::mem::take)
                .unwrap_or_default(),
            tree_effects: memo
                .tree_effects
                .borrow_mut()
                .as_mut()
                .map(std::mem::take)
                .unwrap_or_default(),
        }
    }

    /// Seed the active `QueryMemo` with the `shared_reads`-guarded maps when
    /// the candidate card is proven inert against `shared_reads`.
    pub(crate) fn seed_policy_memo_shared(&self, shared: &PolicyMemoShared) {
        let memo = &self.query_memo;
        if let Some(map) = memo.lux_alloc.borrow_mut().as_mut() {
            map.clone_from(&shared.lux_alloc);
        }
        if let Some(map) = memo.powered.borrow_mut().as_mut() {
            map.clone_from(&shared.powered);
        }
        if let Some(map) = memo.regional.borrow_mut().as_mut() {
            map.clone_from(&shared.regional);
        }
        if let Some(map) = memo.amenities.borrow_mut().as_mut() {
            map.clone_from(&shared.amenities);
        }
    }

    /// Temporarily move `reusable`'s strictly policy-independent maps into the
    /// active outermost `QueryMemo` and swap them back out when the returned
    /// guard drops (before the `QueryMemo` itself drops).
    pub(crate) fn attach_policy_memo_reusable<'a>(
        &'a self,
        reusable: &'a mut PolicyMemoReusable,
        active: bool,
    ) -> PolicyMemoReusableGuard<'a> {
        if active {
            let memo = &self.query_memo;
            if let Some(map) = memo.appeal.borrow_mut().as_mut() {
                std::mem::swap(map, &mut reusable.appeal);
            }
            if let Some(map) = memo.lux_names.borrow_mut().as_mut() {
                std::mem::swap(map, &mut reusable.lux_names);
            }
            if let Some(map) = memo.national_parks.borrow_mut().as_mut() {
                std::mem::swap(map, &mut reusable.national_parks);
            }
            if let Some(map) = memo.regional_slots.borrow_mut().as_mut() {
                std::mem::swap(map, &mut reusable.regional_slots);
            }
            if let Some(map) = memo.wonder_effects.borrow_mut().as_mut() {
                std::mem::swap(map, &mut reusable.wonder_effects);
            }
            if let Some(map) = memo.tree_effects.borrow_mut().as_mut() {
                std::mem::swap(map, &mut reusable.tree_effects);
            }
        }
        PolicyMemoReusableGuard {
            game: self,
            reusable,
            active,
        }
    }

    /// Temporarily toggle one policy card on `pid`, run read-only `what_if`,
    /// and restore the exact original deck without bumping
    /// `players.epoch_beyond_sight()` or recomputing unchanged tech/civic
    /// bitsets in `player_fast`.
    pub(crate) fn with_toggled_policy<R>(
        &mut self,
        pid: usize,
        card: Name,
        remove: bool,
        what_if: impl FnOnce(&Self) -> R,
    ) -> R {
        let saved_policy_cache = {
            let mut slots = self.query_memo.player_fast.borrow_mut();
            slots.get_mut(pid).and_then(|slot| {
                slot.as_mut().map(|arc| {
                    let entry = Arc::make_mut(arc);
                    let totals = entry.policy_totals.take();
                    let mask = std::mem::replace(&mut entry.policy_key_mask, 0);
                    let snap = std::mem::take(&mut entry.policies_snapshot);
                    (totals, mask, snap)
                })
            })
        };
        self.players.mutate_policies_only(pid, |policies| {
            if remove {
                policies.remove(&card);
            } else {
                policies.insert(card);
            }
        });
        self.board_written();
        let result = what_if(self);
        self.players.mutate_policies_only(pid, |policies| {
            if remove {
                policies.insert(card);
            } else {
                policies.remove(&card);
            }
        });
        {
            let mut slots = self.query_memo.player_fast.borrow_mut();
            if let Some(Some(arc)) = slots.get_mut(pid) {
                let entry = Arc::make_mut(arc);
                if let Some((totals, mask, snap)) = saved_policy_cache {
                    entry.policy_totals = totals;
                    entry.policy_key_mask = mask;
                    entry.policies_snapshot = snap;
                } else {
                    entry.policy_totals = None;
                    entry.policy_key_mask = 0;
                    entry.policies_snapshot.clear();
                }
            }
        }
        self.board_written();
        result
    }

    #[cold]
    #[inline(never)]
    fn populate_player_fast(&self, pid: usize, epoch: u64) {
        let mut slots = self.query_memo.player_fast.borrow_mut();
        if slots.len() <= pid {
            slots.resize(pid + 1, None);
        }
        if let Some(arc) = slots[pid].as_mut() {
            if Arc::ptr_eq(&arc.rules, &self.rules) {
                let entry = Arc::make_mut(arc);
                self.refresh_player_fast_entry(pid, epoch, entry);
                return;
            }
        }
        slots[pid] = Some(Arc::new(self.build_player_fast_entry(pid, epoch)));
    }

    #[inline]
    fn with_player_fast<R>(
        &self,
        pid: usize,
        read: impl FnOnce(&PlayerFastEntry) -> R,
    ) -> Option<R> {
        let epoch = self.players.seat_epoch(pid)?;
        {
            let slots = self.query_memo.player_fast.borrow();
            if let Some(Some(entry)) = slots.get(pid) {
                if entry.epoch == epoch && Arc::ptr_eq(&entry.rules, &self.rules) {
                    return Some(read(entry));
                }
            }
        }
        self.populate_player_fast(pid, epoch);
        let slots = self.query_memo.player_fast.borrow();
        slots.get(pid)?.as_deref().map(read)
    }

    #[inline]
    pub(in crate::game) fn player_civ_and_pantheon_idx(
        &self,
        pid: usize,
    ) -> Option<(Option<usize>, Option<usize>)> {
        self.with_player_fast(pid, |entry| (entry.civ_idx, entry.pantheon_idx))
    }

    #[inline]
    pub(in crate::game) fn player_civ_spec(&self, pid: usize) -> Option<&crate::rules::CivSpec> {
        let idx = self.with_player_fast(pid, |entry| entry.civ_idx)??;
        self.rules.civs.value_at(idx)
    }

    #[inline]
    pub(in crate::game) fn player_pantheon_spec(
        &self,
        pid: usize,
    ) -> Option<&crate::rules::BeliefSpec> {
        let idx = self.with_player_fast(pid, |entry| entry.pantheon_idx)??;
        self.rules.beliefs.pantheon.value_at(idx)
    }

    #[inline]
    pub(in crate::game) fn player_gov_spec(&self, pid: usize) -> Option<&crate::rules::GovSpec> {
        let idx = self.with_player_fast(pid, |entry| entry.gov_idx)??;
        self.rules.governments.value_at(idx)
    }

    #[inline]
    pub(in crate::game) fn player_fast_era(&self, pid: usize) -> Option<usize> {
        self.with_player_fast(pid, |entry| entry.era)
    }

    #[inline]
    pub(in crate::game) fn player_tech_civic_bits(&self, pid: usize) -> Option<(u128, u128)> {
        self.with_player_fast(pid, |entry| (entry.tech_bits, entry.civic_bits))
    }

    #[allow(clippy::type_complexity)]
    #[inline]
    pub(in crate::game) fn player_fast_yield_ctx(
        &self,
        pid: usize,
    ) -> Option<(u128, u128, Option<usize>, Option<usize>, usize, bool)> {
        self.with_player_fast(pid, |entry| {
            (
                entry.tech_bits,
                entry.civic_bits,
                entry.civ_idx,
                entry.pantheon_idx,
                entry.era,
                entry.uses_civ6,
            )
        })
    }

    #[inline]
    pub(in crate::game) fn player_fast_prod_ctx(
        &self,
        pid: usize,
    ) -> Option<(u128, u128, Option<usize>, bool)> {
        self.with_player_fast(pid, |entry| {
            (
                entry.tech_bits,
                entry.civic_bits,
                entry.civ_idx,
                entry.uses_civ6,
            )
        })
    }

    #[inline]
    pub(in crate::game) fn has_tech_with_bits(
        &self,
        pid: usize,
        bits: Option<(u128, u128)>,
        tech: Name,
    ) -> bool {
        if let (Some((tech_bits, _)), Some(idx)) = (bits, self.rules.techs.position_of(tech)) {
            if idx < 128 {
                return (tech_bits & (1u128 << idx)) != 0;
            }
        }
        self.players[pid].techs.contains(&tech)
    }

    #[inline]
    pub(in crate::game) fn has_civic_with_bits(
        &self,
        pid: usize,
        bits: Option<(u128, u128)>,
        civic: Name,
    ) -> bool {
        if let (Some((_, civic_bits)), Some(idx)) = (bits, self.rules.civics.position_of(civic)) {
            if idx < 128 {
                return (civic_bits & (1u128 << idx)) != 0;
            }
        }
        self.players[pid].civics.contains(&civic)
    }

    #[inline]
    pub(in crate::game) fn unlocked_with_bits(
        &self,
        pid: usize,
        bits: Option<(u128, u128)>,
        tech: &Option<Name>,
        civic: &Option<Name>,
    ) -> bool {
        if let Some(t) = tech {
            if !self.has_tech_with_bits(pid, bits, *t) {
                return false;
            }
        }
        if let Some(c) = civic {
            if !self.has_civic_with_bits(pid, bits, *c) {
                return false;
            }
        }
        true
    }

    #[inline]
    pub(in crate::game) fn has_tech(&self, pid: usize, tech: Name) -> bool {
        if let Some(idx) = self.rules.techs.position_of(tech) {
            if idx < 128 {
                if let Some(bits) = self.with_player_fast(pid, |entry| entry.tech_bits) {
                    return (bits & (1u128 << idx)) != 0;
                }
            }
        }
        self.players[pid].techs.contains(&tech)
    }

    #[inline]
    pub(in crate::game) fn has_civic(&self, pid: usize, civic: Name) -> bool {
        if let Some(idx) = self.rules.civics.position_of(civic) {
            if idx < 128 {
                if let Some(bits) = self.with_player_fast(pid, |entry| entry.civic_bits) {
                    return (bits & (1u128 << idx)) != 0;
                }
            }
        }
        self.players[pid].civics.contains(&civic)
    }

    /// Pre-summed numeric policy-card total for an interned effect key across
    /// `pid`'s slotted cards (summed in `BTreeSet` iteration order).
    #[inline]
    pub(in crate::game) fn player_policy_effect_sum(&self, pid: usize, named: Name) -> f64 {
        let Some((player, epoch)) = self.players.0.get(pid) else {
            return 0.0;
        };
        if player.policies.is_empty() {
            return 0.0;
        }
        let epoch = *epoch;
        {
            let slots = self.query_memo.player_fast.borrow();
            if let Some(Some(entry)) = slots.get(pid) {
                if entry.epoch == epoch && Arc::ptr_eq(&entry.rules, &self.rules) {
                    if let Some(totals) = entry.policy_totals.as_ref() {
                        if (entry.policy_key_mask & (1u64 << (named.id() & 63))) == 0 {
                            return 0.0;
                        }
                        return totals
                            .iter()
                            .find_map(|&(key, sum)| (key == named).then_some(sum))
                            .unwrap_or(0.0);
                    }
                }
            }
        }
        self.player_policy_effect_sum_slow(pid, epoch, named)
    }

    /// Fast rejection for unit-scoped policy queries when `player_fast` already
    /// holds the player's slotted policy effect totals for the current epoch.
    #[inline]
    pub(in crate::game) fn player_policy_may_have_effect(&self, pid: usize, named: Name) -> bool {
        let Some((player, epoch)) = self.players.0.get(pid) else {
            return false;
        };
        if player.policies.is_empty() {
            return false;
        }
        let epoch = *epoch;
        let slots = self.query_memo.player_fast.borrow();
        if let Some(Some(entry)) = slots.get(pid) {
            if entry.epoch == epoch && Arc::ptr_eq(&entry.rules, &self.rules) {
                if let Some(totals) = entry.policy_totals.as_ref() {
                    if (entry.policy_key_mask & (1u64 << (named.id() & 63))) == 0 {
                        return false;
                    }
                    return totals.iter().any(|&(key, _)| key == named);
                }
            }
        }
        true
    }

    #[cold]
    #[inline(never)]
    fn player_policy_effect_sum_slow(&self, pid: usize, epoch: u64, named: Name) -> f64 {
        let player = &self.players.0[pid].0;
        let mut slots = self.query_memo.player_fast.borrow_mut();
        if slots.len() <= pid {
            slots.resize(pid + 1, None);
        }
        if let Some(arc) = slots[pid].as_mut() {
            if Arc::ptr_eq(&arc.rules, &self.rules) {
                if arc.epoch != epoch {
                    let entry = Arc::make_mut(arc);
                    self.refresh_player_fast_entry(pid, epoch, entry);
                }
                if let Some(totals) = arc.policy_totals.as_ref() {
                    if (arc.policy_key_mask & (1u64 << (named.id() & 63))) == 0 {
                        return 0.0;
                    }
                    return totals
                        .iter()
                        .find_map(|&(key, sum)| (key == named).then_some(sum))
                        .unwrap_or(0.0);
                }
            } else {
                slots[pid] = Some(Arc::new(self.build_player_fast_entry(pid, epoch)));
            }
        } else {
            slots[pid] = Some(Arc::new(self.build_player_fast_entry(pid, epoch)));
        }
        let mut totals: Vec<(Name, f64)> = Vec::new();
        let mut mask = 0u64;
        for &card in &player.policies {
            if let Some(spec) = self.rules.policies.get_interned(card) {
                for (key, value) in spec.effects.iter_named() {
                    mask |= 1u64 << (key.id() & 63);
                    if let Some((_, sum)) = totals.iter_mut().find(|(k, _)| *k == key) {
                        *sum += value;
                    } else {
                        totals.push((key, value));
                    }
                }
            }
        }
        let answer = if (mask & (1u64 << (named.id() & 63))) == 0 {
            0.0
        } else {
            totals
                .iter()
                .find_map(|&(key, sum)| (key == named).then_some(sum))
                .unwrap_or(0.0)
        };
        if let Some(arc) = slots[pid].as_mut() {
            let entry = Arc::make_mut(arc);
            entry.policies_snapshot.clear();
            entry
                .policies_snapshot
                .extend(player.policies.iter().copied());
            entry.policy_key_mask = mask;
            entry.policy_totals = Some(totals);
        }
        answer
    }

    /// Leader/civ ability check (data in civs.json, effects keyed by name).
    #[inline]
    pub fn has_ability(&self, pid: usize, ability: &str) -> bool {
        if let Some((true, Some(civ_idx))) =
            self.with_player_fast(pid, |entry| (entry.uses_civ6, entry.civ_idx))
        {
            if self
                .rules
                .civs
                .value_at(civ_idx)
                .is_some_and(|c| c.ability == ability)
            {
                return true;
            }
        }
        (!self.rules.effect_index.granted_abilities.is_empty()
            || self
                .players
                .get(pid)
                .is_some_and(|p| !p.attached_modifiers.is_empty()))
            && self.modifier_grants_ability(pid, ability)
    }

    /// What this player's signature ability is worth under a named modifier,
    /// for the abilities whose whole effect is a number the engine already
    /// applies from somewhere else. Zero for a civilization that declares no
    /// such effect, and for city-states and barbarians, which are not seated
    /// from the civilization roster at all.
    ///
    /// See `CivSpec::effects` for the vocabulary. Abilities the engine cannot
    /// express as a modifier stay keyed by name in [`Game::has_ability`].
    #[inline]
    pub fn civ_effect(&self, pid: usize, effect: impl crate::effect_map::EffectKey) -> f64 {
        let Some((true, Some(civ_idx))) =
            self.with_player_fast(pid, |entry| (entry.uses_civ6, entry.civ_idx))
        else {
            return 0.0;
        };
        self.rules
            .civs
            .value_at(civ_idx)
            .and_then(|civ| effect.in_effects(&civ.effects))
            .unwrap_or(0.0)
    }

    /// A city that has just grown gains 50 Pressure for its majority religion,
    /// or 50 atheist/pantheon Pressure when it follows none.
    fn apply_growth_pressure(&mut self, cid: u32) {
        let majority = self.city_religion(&self.cities[&cid]).map(str::to_string);
        let city = self.cities.get_mut(&cid).unwrap();
        match majority {
            Some(religion) => *city.pressure.entry(religion).or_insert(0.0) += 50.0,
            None => city.atheist_pressure += 50.0,
        }
    }

    fn do_choose_secret_society(&mut self, pid: usize, society: &str) -> Result<(), String> {
        if !self.game_mode("secret_societies")
            || !self.players[pid].is_major()
            || self.players[pid].secret_society.is_some()
            || !self.players[pid]
                .civics
                .contains(&crate::name!("code_of_laws"))
            || !matches!(
                society,
                "hermetic_order" | "owls_of_minerva" | "voidsingers"
            )
        {
            return Err("secret society cannot be chosen".into());
        }
        self.players[pid].secret_society = Some(society.to_string());
        Ok(())
    }

    fn do_spread(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let u = self.own_unit(pid, uid)?;
        let spread = self.rules.units[u.kind].religious_spread;
        if spread <= 0.0 || u.charges <= 0 || u.moves_left <= 0.0 {
            return Err("religious unit has no spread charges".into());
        }
        let religion = u
            .religion
            .clone()
            .ok_or_else(|| "unit has no religion to spread".to_string())?;
        let cid = self
            .city_at(u.pos)
            .or_else(|| self.nbrs(u.pos).into_iter().find_map(|n| self.city_at(n)))
            .ok_or_else(|| "no city in range".to_string())?;
        let previous_religion = self.city_religion(&self.cities[&cid]).map(str::to_string);
        let target_owner = self.cities[&cid].owner;
        let pressure_ignored = self.city_ignores_foreign_religion(&self.cities[&cid], &religion);
        // Host majority/warning markers are not accumulated pressure. The
        // next snapshot can report a conversion; arithmetic on 100/60/50
        // markers cannot predict how many native charges it takes.
        if !pressure_ignored && !self.observed_city_religion_markers.contains(&cid) {
            let (added, eviction) = self.religious_spread_effect(&u, target_owner != pid);
            let city = self.cities.get_mut(&cid).unwrap();
            for (faith, pressure) in city.pressure.iter_mut() {
                if *faith != religion {
                    *pressure *= 1.0 - eviction;
                }
            }
            *city.pressure.entry(religion.clone()).or_insert(0.0) += added;
        }
        let converted = previous_religion.as_deref() != Some(religion.as_str())
            && self.city_religion(&self.cities[&cid]) == Some(religion.as_str());
        if converted {
            // Indulgence Vendor: 100 Gold when the unit "converts a city to
            // your Religion for the first time".
            let indulgence = self.promotion_effect(&u, crate::name!("gold_per_conversion"));
            if indulgence > 0.0 {
                let key = format!("indulgence_first_conversion:{cid}");
                if self.players[pid].counters.insert(key, 1).is_none() {
                    self.players[pid].gold += indulgence;
                }
            }
            self.break_promises_on_conversion(pid, target_owner);
            self.call_religious_emergency(pid, cid, &religion);
            if self.grants_city_state_unique_bonus(pid, "Fez")
                && self.players[pid].religion.as_deref() == Some(religion.as_str())
            {
                let key = format!("fez_first_conversion:{cid}");
                if self.players[pid].counters.insert(key, 1).is_none() {
                    let population = self.cities[&cid].pop as f64;
                    self.players[pid].research_overflow += self.game_speed.scale(20.0 * population);
                }
            }
        }
        let mu = self.units.get_mut(&uid).unwrap();
        mu.charges -= 1;
        mu.moves_left = 0.0;
        mu.acted = true;
        if self.units[&uid].charges <= 0 {
            self.remove_unit(uid);
        }
        self.check_religious_victory();
        Ok(())
    }

    /// Nobody condemns a unit that "adheres to the Religion that you founded".
    pub(crate) fn founded_the_faith_of(&self, pid: usize, unit: &Unit) -> bool {
        unit.religion.is_some() && unit.religion == self.players[pid].religion
    }

    fn do_condemn_heretic(&mut self, pid: usize, uid: u32, target_id: u32) -> Result<(), String> {
        let unit = self.own_unit(pid, uid)?;
        let target = self
            .units
            .get(&target_id)
            .cloned()
            .ok_or_else(|| "no such religious unit".to_string())?;
        let congress_condemnation = target
            .religion
            .as_deref()
            .is_some_and(|religion| self.congress_effect_active("world_religion", "B", religion));
        if self.rules.units[unit.kind].class != "military"
            || self.is_embarked(&unit)
            || self.rules.units[target.kind].class != "religious"
            || (!self.is_at_war(pid, target.owner) && !congress_condemnation)
            || self.founded_the_faith_of(pid, &target)
            || unit.pos != target.pos
            || unit.moves_left <= 0.0
        {
            return Err("cannot condemn that unit".into());
        }
        let religion = target
            .religion
            .clone()
            .ok_or_else(|| "target has no religion".to_string())?;
        self.remove_unit(target_id);
        // The loss side of the raid ledger. A condemned Missionary is removed
        // here rather than through `record_kill` or `resolve_entered_units`,
        // so until 2026-08-24 the barbarians could wipe a whole religious
        // corps and no counter said so. Free Cities also carry
        // `is_barbarian`; only the true barbarian seat's blows count.
        if self.players[pid].is_barbarian && !self.players[pid].is_free_city {
            bump(
                &mut self.players[target.owner],
                "religious_lost_to_barbarians",
            );
        }
        bump(
            &mut self.players[pid],
            &format!("condemned:{}", target.kind),
        );
        self.religious_combat_pressure(
            None,
            &religion,
            target.pos,
            religion::RELIGIOUS_COMBAT_RADIUS,
            125.0,
        );
        if self.congress_effect_active("world_religion", "B", &religion) {
            self.players[pid].diplomatic_favor += 25.0;
        }
        let unit = self.units.get_mut(&uid).unwrap();
        unit.moves_left = 0.0;
        unit.acted = true;
        self.check_religious_victory();
        Ok(())
    }

    fn do_remove_heresy(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let inquisitor = self.own_unit(pid, uid)?;
        if inquisitor.kind != "inquisitor"
            || inquisitor.charges <= 0
            || inquisitor.moves_left <= 0.0
        {
            return Err("not an Inquisitor with charges".into());
        }
        let religion = inquisitor
            .religion
            .clone()
            .ok_or_else(|| "Inquisitor has no religion".to_string())?;
        let cid = self
            .city_at(inquisitor.pos)
            .filter(|cid| self.cities[cid].owner == pid)
            .ok_or_else(|| "Remove Heresy requires a friendly City Center".to_string())?;
        let left = self.heresy_left(pid);
        for (name, pressure) in self.cities.get_mut(&cid).unwrap().pressure.iter_mut() {
            if *name != religion {
                *pressure *= left;
            }
        }
        let unit = self.units.get_mut(&uid).unwrap();
        unit.charges -= 1;
        unit.moves_left = 0.0;
        unit.acted = true;
        if unit.charges <= 0 {
            self.remove_unit(uid);
        }
        self.check_religious_victory();
        Ok(())
    }

    fn do_launch_inquisition(&mut self, pid: usize, uid: u32) -> Result<(), String> {
        let apostle = self.own_unit(pid, uid)?;
        if apostle.kind != "apostle"
            || apostle.moves_left <= 0.0
            || apostle.religion != self.players[pid].religion
            || apostle.charges < self.inquisition_launch_charges(pid)
            || self.players[pid]
                .counters
                .get("inquisition")
                .copied()
                .unwrap_or(0)
                > 0
        {
            return Err("cannot launch an inquisition".into());
        }
        let holy = self.players[pid]
            .holy_city
            .ok_or_else(|| "religion has no holy city".to_string())?;
        let holy_pos = self
            .cities
            .get(&holy)
            .map(|city| city.pos)
            .ok_or_else(|| "holy city is missing".to_string())?;
        if self.wdist(apostle.pos, holy_pos) > 1 {
            return Err("Apostle must be at its Holy Site".into());
        }
        // "These uses consume the Apostle", except under the Dark Age card,
        // where the launch is one charge and the Apostle stays, spent for the
        // turn.
        let launcher = self.units.get_mut(&uid).unwrap();
        launcher.charges -= 1;
        launcher.moves_left = 0.0;
        launcher.acted = true;
        if launcher.charges <= 0 || !self.inquisition_costs_one_charge(pid) {
            self.remove_unit(uid);
        }
        bump(&mut self.players[pid], "inquisition");
        self.first_historic_moment(
            pid,
            "inquisition_launched",
            Some("MOMENT_INQUISITION_LAUNCHED"),
            Some("MOMENT_INQUISITION_LAUNCHED_FIRST_IN_WORLD"),
        );
        Ok(())
    }

    /// Passive spread: cities pressure other cities within ten tiles, while
    /// active Trade Routes exchange additional pressure per turn — 1 to the
    /// route's destination and 0.5 back to its origin.
    #[inline(never)]
    fn process_pressure(&mut self, pid: usize) {
        if !self.cities.values().any(|c| !c.pressure.is_empty()) {
            return;
        }
        let sources: Vec<(Pos, String, f64, i32)> = self
            .cities
            .values()
            .filter_map(|c| {
                self.city_religion(c).map(|r| {
                    let strength = self.passive_pressure_base(c, r)
                        * (1.0 + self.belief_pressure_pct(r) / 100.0)
                        * (1.0
                            + (self.governor_effect(
                                c.owner,
                                c.id,
                                crate::name!("religious_pressure_pct"),
                            ) + self.city_active_project_effect(c, "religious_pressure_pct"))
                                / 100.0);
                    let range = (10.0
                        * (1.0
                            + self.religion_belief_effect(r, crate::name!("pressure_range_pct"))
                                / 100.0))
                        .floor() as i32;
                    (c.pos, r.to_string(), strength, range)
                })
            })
            .collect();
        if sources.is_empty() {
            return;
        }
        let targets: Vec<u32> = self.player_city_ids(pid);
        // Exodus of the Evangelists pays for the first time each city takes
        // the founder's religion; only `targets` receive pressure below.
        let before: Vec<(u32, Option<String>)> = targets
            .iter()
            .map(|&cid| {
                (
                    cid,
                    self.city_religion(&self.cities[&cid]).map(str::to_string),
                )
            })
            .collect();
        let mut route_religions: Vec<(String, f64)> = Vec::new();
        for cid in targets {
            let cpos = self.cities[&cid].pos;
            let mut passive_hits: Vec<(usize, f64)> = Vec::new();
            for (sidx, (spos, r, amt, range)) in sources.iter().enumerate() {
                if *spos != cpos
                    && self.wdist(*spos, cpos) <= *range
                    && !self.city_ignores_foreign_religion(&self.cities[&cid], r)
                    && !self.religious_alliance_blocks_pressure(&self.cities[&cid], r)
                {
                    passive_hits.push((sidx, *amt));
                }
            }
            if !passive_hits.is_empty() {
                let city = self.cities.get_mut(&cid).unwrap();
                for (sidx, amt) in passive_hits {
                    let r = &sources[sidx].1;
                    if let Some(v) = city.pressure.get_mut(r.as_str()) {
                        *v += amt;
                    } else {
                        city.pressure.insert(r.clone(), amt);
                    }
                }
            }
            if !self.routes.is_empty() {
                route_religions.clear();
                for route in &self.routes {
                    // A route is directional: the shipped
                    // RELIGION_SPREAD_TRADE_ROUTE_PRESSURE_FOR_DESTINATION is
                    // 1.0 and _FOR_ORIGIN is 0.5, so the city the trader
                    // travels *to* takes twice the pressure the origin does.
                    let (other, share) = if route.origin == cid {
                        (route.dest, 0.5)
                    } else if route.dest == cid {
                        (route.origin, 1.0)
                    } else {
                        continue;
                    };
                    if let Some(city) = self.cities.get(&other) {
                        if let Some(religion) = self.city_religion(city) {
                            let amt = share
                                * self.leader_route_pressure(route.owner)
                                * (1.0
                                    + self.governor_effect(
                                        city.owner,
                                        city.id,
                                        crate::name!("religious_pressure_pct"),
                                    ) / 100.0);
                            route_religions.push((religion.to_string(), amt));
                        }
                    }
                }
                if !route_religions.is_empty() {
                    let mut accepted: Vec<(usize, f64)> = Vec::new();
                    for (ridx, (religion, amount)) in route_religions.iter().enumerate() {
                        if self.city_ignores_foreign_religion(&self.cities[&cid], religion) {
                            continue;
                        }
                        if self.religious_alliance_blocks_pressure(&self.cities[&cid], religion) {
                            continue;
                        }
                        accepted.push((ridx, *amount));
                    }
                    if !accepted.is_empty() {
                        let city = self.cities.get_mut(&cid).unwrap();
                        for (ridx, amount) in accepted {
                            let religion = &route_religions[ridx].0;
                            if let Some(v) = city.pressure.get_mut(religion.as_str()) {
                                *v += amount;
                            } else {
                                city.pressure.insert(religion.clone(), amount);
                            }
                        }
                    }
                }
            }
        }
        self.award_conversion_era_score(&before);
        self.check_religious_victory();
    }

    /// Religious victory: "make your Religion the predominant Religion for
    /// every other major civilization in the game" — a majority of each
    /// rival's cities. The founder's own cities are not part of the test, and
    /// neither are city-states.
    fn check_religious_victory(&mut self) {
        self.award_religious_unity_envoys();
        // The sweep below can only ever crown a religious winner, and
        // `set_winner` refuses that crown whenever the lobby has Religious
        // Victory switched off — so with the condition disabled the whole
        // O(majors × rivals × cities) scan is a no-op that was still paid once
        // per player turn. The envoy award above is an ordinary envoy
        // mechanic, not a victory check, and keeps running either way.
        if !self.victory_conditions.religious {
            return;
        }
        if self.is_finished() {
            return;
        }
        for p in 0..self.players.len() {
            if !self.victory_eligible(p) {
                continue;
            }
            if self.players[p].team.is_some() {
                let team_religions: BTreeSet<String> = self
                    .team_members(p)
                    .into_iter()
                    .filter_map(|member| self.players[member].religion.clone())
                    .collect();
                if team_religions.is_empty() {
                    continue;
                }
                let opponents: Vec<&Player> = self
                    .players
                    .iter()
                    .filter(|other| {
                        other.alive
                            && other.is_major()
                            && other.id != p
                            && !self.same_team(p, other.id)
                    })
                    .collect();
                let all_opponents_converted = !opponents.is_empty()
                    && opponents.iter().all(|other| {
                        let cities: Vec<&City> = self
                            .cities
                            .values()
                            .filter(|city| city.owner == other.id)
                            .collect();
                        !cities.is_empty()
                            && team_religions.iter().any(|religion| {
                                cities
                                    .iter()
                                    .filter(|city| {
                                        self.city_religion(city) == Some(religion.as_str())
                                    })
                                    .count()
                                    * 2
                                    > cities.len()
                            })
                    });
                if all_opponents_converted && self.set_winner(p, "religious") {
                    return;
                }
                continue;
            }
            let religion = match &self.players[p].religion {
                Some(r) => r.clone(),
                None => continue,
            };
            let rivals: Vec<usize> = self
                .players
                .iter()
                .filter(|o| o.alive && o.is_major() && o.id != p)
                .map(|o| o.id)
                .collect();
            // Nobody left to convert is a conquest, not a conversion: an empty
            // list would otherwise satisfy "every other civilization" and hand
            // the last survivor a religious win in a lobby with domination off.
            if rivals.is_empty() {
                continue;
            }
            let mut all = true;
            for o in rivals {
                let cities: Vec<&City> = self.cities.values().filter(|c| c.owner == o).collect();
                if cities.is_empty() {
                    all = false; // a civ without cities cannot be converted
                    break;
                }
                let following = cities
                    .iter()
                    .filter(|c| self.city_religion(c) == Some(religion.as_str()))
                    .count();
                if following * 2 <= cities.len() {
                    all = false;
                    break;
                }
            }
            if all && self.set_winner(p, "religious") {
                return;
            }
        }
    }

    // -------------------------------------------------- great people

    /// Player-level yields the empire collects each turn beside its cities:
    /// founder-belief income, the Faith from unused Great Person points, and
    /// the policy income that pays per Envoy or per tributary. All sit on
    /// Civilization VI's top bar next to the city sum, so every reader of
    /// "yields per turn" adds this to the cities.
    pub fn player_yield_extras(&self, pid: usize) -> Yields {
        self.player_yield_extras_inner(pid, true)
    }

    /// The public Science and Culture readback can omit the Great Person
    /// census. Its sole contribution here is Faith. Keep the accumulation
    /// order for every caller that reads the full income.
    fn player_yield_extras_inner(&self, pid: usize, include_point_faith: bool) -> Yields {
        let mut extras = self.founder_belief_yields(pid);
        if include_point_faith {
            extras.faith += self.unused_great_person_faith(pid);
            extras.faith += self.leader_peaceful_founder_faith(pid);
        }
        extras.add(self.player_policy_yields(pid));
        extras
    }

    /// Policy income paid to the PLAYER rather than to any city: Merchant
    /// Confederation's and an Emergency's Gold per placed Envoy
    /// (`MODIFIER_PLAYER_ADJUST_YIELD_CHANGE_PER_USED_INFLUENCE_TOKEN`) and
    /// Raj's Science, Culture, Faith and Gold per tributary
    /// (`MODIFIER_PLAYER_ADJUST_YIELD_CHANGE_PER_TRIBUTARY`). None of it is a
    /// line of a city's ledger — the host's capital showed no trace of 27
    /// Envoys' Gold — so it is banked with the founder-belief income at turn
    /// end and reported beside the city sum, not inside the Palace city.
    pub fn player_policy_yields(&self, pid: usize) -> Yields {
        let mut yields = Yields::default();
        let Some(player) = self.players.get(pid) else {
            return yields;
        };
        if player.is_minor || player.is_barbarian {
            return yields;
        }
        let envoys: i64 = player.envoys.iter().map(|(_, count)| *count).sum();
        yields.gold += envoys as f64 * self.policy_effect(pid, crate::name!("gold_per_envoy"));
        yields.gold += envoys as f64
            * player
                .counters
                .get("emergency_gold_per_envoy")
                .copied()
                .unwrap_or(0) as f64;
        let raj_rate = self.policy_effect(pid, crate::name!("suzerain_all_yields"));
        if raj_rate != 0.0 {
            let suzerains = self
                .players
                .iter()
                .filter(|minor| {
                    minor.is_minor && !minor.is_barbarian && self.suzerain_of(minor.id) == Some(pid)
                })
                .count() as f64;
            let raj = suzerains * raj_rate;
            yields.gold += raj;
            yields.science += raj;
            yields.culture += raj;
            yields.faith += raj;
        }
        yields
    }

    fn highest_active_alliance_level(&self, pid: usize) -> i32 {
        self.players[pid]
            .alliances
            .values()
            .filter(|alliance| alliance.ends > self.turn)
            .map(|alliance| alliance.level)
            .max()
            .unwrap_or(0)
    }

    /// +% production toward the item at the head of a city's queue from
    /// slotted policy cards (Agoge, Maneuver, Maritime Industries, Ilkum,
    /// Colonization, Feudal Contract, Limes).
    pub fn item_prod_mult(&self, pid: usize, cid: u32, item: Option<&Item>) -> f64 {
        let mut bonus: f64 = 0.0;
        if let Some(gift) = seat_gift().filter(|g| g.space > 0.0 && self.is_handicap_exempt(pid)) {
            let space = match item {
                Some(Item::Project { project }) => Self::is_space_race_project(project.as_str()),
                Some(Item::District { district, .. }) => district.as_str() == "spaceport",
                _ => false,
            };
            if space {
                bonus += gift.space / 100.0;
            }
        }
        let city = &self.cities[&cid];
        let player = &self.players[pid];
        let has_economic = !city.products.is_empty() || self.game_mode("monopolies");
        match item {
            Some(Item::Unit { unit }) | Some(Item::Formation { unit, .. }) => {
                let spec = &self.rules.units[unit];
                bonus += self.gov_effects(pid).unit_production_pct / 100.0;
                // Flower Power's ADJUST_UNIT_PRODUCTION_MODIFIER (-100).
                bonus += self.policy_effect(pid, crate::name!("unit_production_pct")) / 100.0;
                if has_economic {
                    let is_military = spec.class == "military";
                    let is_civilian = matches!(unit.as_str(), "builder" | "settler" | "trader");
                    if is_military || is_civilian {
                        let economic = self.city_resource_industry_effects(city);
                        if is_military {
                            bonus += economic.military_unit_production_pct / 100.0;
                        }
                        if is_civilian {
                            bonus += economic.civilian_unit_production_pct / 100.0;
                        }
                    }
                }
                // `MINOR_CIV_DEFAULT_TRAIT`: a city-state trains Builders 200%
                // faster, and military units too while it holds fewer than 10
                // of them (`PLAYER_HAS_SMALL_MILITARY`).
                if player.is_minor
                    && !player.is_barbarian
                    && (unit == "builder"
                        || (spec.class == "military"
                            && self.units.by_owner_arc().get(pid).is_none_or(|ids| {
                                ids.iter()
                                    .filter(|id| {
                                        self.units.get(id).is_some_and(|held| {
                                            self.rules.units[held.kind].class == "military"
                                        })
                                    })
                                    .take(10)
                                    .count()
                                    < 10
                            })))
                {
                    bonus += 2.0;
                }
                if spec.class == "military"
                    && !player.alliances.is_empty()
                    && self
                        .alliance_partner(pid, "military", 2)
                        .is_some_and(|partner| {
                            self.at_war_with_a_major(pid) || self.at_war_with_a_major(partner)
                        })
                {
                    bonus += 0.15;
                }
                // COMMEMORATION_MILITARY_GA_PRODUCTION: 15, support units too.
                // (POLICY_TO_ARMS_GA_PRODUCTION's 25 is Dramatic Ages' card.)
                if matches!(spec.class.as_str(), "military" | "support")
                    && self.dedication_active(pid, "to_arms")
                {
                    bonus += 0.15;
                }
                if unit == "builder" {
                    bonus +=
                        self.policy_effect(pid, crate::name!("builder_production_pct")) / 100.0;
                }
                if unit == "settler" {
                    bonus +=
                        self.policy_effect(pid, crate::name!("settler_production_pct")) / 100.0;
                    if !city.buildings.is_empty() {
                        bonus += self
                            .city_building_effect(city, crate::name!("settler_production_pct"))
                            / 100.0;
                    }
                }
                if spec.domain.as_deref() == Some("sea") {
                    bonus += self.policy_effect_for_unit(pid, "naval_production_pct", unit) / 100.0;
                    if !city.buildings.is_empty() {
                        bonus += self
                            .city_building_effect(city, crate::name!("naval_unit_production_pct"))
                            / 100.0;
                    }
                }
                if spec.class == "military" {
                    bonus += f64::from(city.keepsakes.military_unit_production_pct) / 100.0;
                }
                if spec.class == "military" && !player.counters.is_empty() {
                    let of = |key: &str| self.great_person_bonus(pid, key) / 100.0;
                    match spec.promotion_class.as_str() {
                        "naval_ranged" => {
                            bonus += of("great_person:naval_ranged_production_pct");
                        }
                        "naval_raider" => {
                            bonus += of("great_person:naval_raider_production_pct");
                        }
                        _ => {}
                    }
                }
                if (spec.domain.as_deref() == Some("sea") || unit == "settler")
                    && !city.districts.is_empty()
                {
                    bonus +=
                        self.city_district_effect(city, "naval_settler_production_pct") / 100.0;
                }
                if spec.domain.as_deref() == Some("air") {
                    bonus += self.policy_effect_for_unit(pid, "air_production_pct", unit) / 100.0;
                }
                if spec.cavalry {
                    bonus +=
                        self.policy_effect_for_unit(pid, "cavalry_production_pct", unit) / 100.0;
                }
                if spec.class == "support" {
                    bonus +=
                        self.policy_effect_for_unit(pid, "support_production_pct", unit) / 100.0;
                }
                if matches!(
                    spec.promotion_class.as_str(),
                    "melee" | "anti_cavalry" | "ranged"
                ) {
                    bonus +=
                        self.policy_effect_for_unit(pid, "infantry_production_pct", unit) / 100.0;
                }
                if spec.promotion_class == "anti_cavalry" {
                    bonus += self
                        .empire_wonder_effect(pid, crate::name!("anti_cavalry_production_pct"))
                        / 100.0;
                }
                if unit == "giant_death_robot" {
                    bonus += self.policy_effect(pid, crate::name!("gdr_production_pct")) / 100.0;
                }
                if unit == "aircraft_carrier" {
                    bonus +=
                        self.policy_effect(pid, crate::name!("carrier_production_pct")) / 100.0;
                }
                if unit == "spy" {
                    bonus += self.policy_effect(pid, crate::name!("spy_production_pct")) / 100.0;
                }
                if spec.class == "military" {
                    let early_pct =
                        self.pantheon_effect(pid, crate::name!("early_military_production_pct"));
                    if early_pct != 0.0 {
                        let unit_era = spec
                            .tech
                            .as_ref()
                            .and_then(|technology| self.rules.techs.get(technology))
                            .map(|technology| technology.era)
                            .or_else(|| {
                                spec.civic
                                    .as_ref()
                                    .and_then(|civic| self.rules.civics.get(civic))
                                    .map(|civic| civic.era)
                            })
                            .unwrap_or(0);
                        if unit_era <= 1 {
                            bonus += early_pct / 100.0;
                        }
                    }
                }
                // Training a formation discounts the queue price itself
                // (item_cost_for_city), including in a live menu quote.
            }
            Some(Item::Building { building }) => {
                let spec = &self.rules.buildings[building];
                if has_economic {
                    bonus += self
                        .city_resource_industry_effects(city)
                        .building_production_pct
                        / 100.0;
                }
                // `MINOR_CIV_PRODUCTION_WALLS`: 200% on all three tiers.
                if player.is_city_state()
                    && matches!(
                        building.as_str(),
                        "walls" | "medieval_walls" | "renaissance_walls"
                    )
                {
                    bonus += 2.0;
                }
                let district = spec
                    .district
                    .map(|district| self.district_family(district))
                    .unwrap_or(crate::name!("city_center"));
                if !self.active_congress_effects.is_empty() {
                    if self.congress_effect_active(
                        "urban_development_treaty",
                        "B",
                        district.as_str(),
                    ) {
                        return 0.0;
                    }
                    if self.congress_effect_active(
                        "urban_development_treaty",
                        "A",
                        district.as_str(),
                    ) {
                        bonus += 1.0;
                    }
                    if self.congress_effect_active("global_energy_treaty", "A", building) {
                        return 0.0;
                    }
                }
                if spec.outer_defense > 0 {
                    bonus += self.policy_effect(pid, crate::name!("wall_production_pct")) / 100.0;
                }
                if matches!(district.as_str(), "encampment" | "harbor") {
                    bonus += self.policy_effect(pid, crate::name!("military_port_production_pct"))
                        / 100.0;
                }
            }
            Some(Item::District { district, pos }) => {
                let family = self.district_family(*district);
                bonus += self.ik_kil_production(*pos);
                if !player.governor_roster.is_empty() {
                    bonus +=
                        self.governor_effect(pid, cid, crate::name!("district_production_pct"))
                            / 100.0;
                }
                bonus += self.gov_effects(pid).district_production_pct / 100.0;
                // City Patron Goddess: CITY_PATRON_GODDESS_DISTRICT_PRODUCTION_MODIFIER,
                // `EFFECT_ADJUST_ALL_DISTRICT_PRODUCTION_MODIFIER` Amount 25,
                // subject `CITY_HAS_0_SPECIALTY_DISTRICTS_REQUIREMENTS` — which
                // is `REQUIREMENT_CITY_HAS_X_SPECIALTY_DISTRICTS` Amount 1 with
                // Inverse set, i.e. the city has none. `MustBeFunctioning 0`, so
                // a district that stands but is pillaged still ends the bonus;
                // one still under construction has not been placed yet and does
                // not. No id in this belief appears in `Expansion2_RemoveData.xml`.
                let first_district_pct =
                    self.pantheon_effect(pid, crate::name!("first_district_production_pct"));
                if first_district_pct != 0.0 && self.city_specialty_district_count(city) == 0 {
                    bonus += first_district_pct / 100.0;
                }
                if matches!(family.as_str(), "encampment" | "harbor") {
                    bonus += self.policy_effect(pid, crate::name!("military_port_production_pct"))
                        / 100.0;
                }
                let civ_pct = match family.as_str() {
                    "dam" => self.civ_effect(pid, crate::name!("dam_district_production_pct")),
                    other => {
                        const SUFFIX: &str = "_district_production_pct";
                        let mut buf = [0u8; 96];
                        let total = other.len() + SUFFIX.len();
                        if total <= buf.len() {
                            buf[..other.len()].copy_from_slice(other.as_bytes());
                            buf[other.len()..total].copy_from_slice(SUFFIX.as_bytes());
                            let key = std::str::from_utf8(&buf[..total]).unwrap();
                            self.civ_effect(pid, key)
                        } else {
                            self.civ_effect(pid, &format!("{other}{SUFFIX}"))
                        }
                    }
                };
                bonus += civ_pct / 100.0;
                if player.is_city_state() {
                    bonus += self.city_state_district_production_pct(pid, family.as_str()) / 100.0;
                }
            }
            Some(Item::Wonder { wonder, pos }) => {
                bonus += self.ik_kil_production(*pos);
                bonus += self.policy_effect(pid, crate::name!("wonder_production_pct")) / 100.0;
                bonus += self.gov_effects(pid).wonder_production_pct / 100.0;
                // ADJUST_WONDER_ERA_PRODUCTION carries a StartEra/EndEra window,
                // and two of the three cards using it are named after a window
                // they do not have: GOTHICARCHITECTURE_MEDIEVALRENAISSANCEWONDER
                // starts at ANCIENT, and SKYSCRAPERS_INDUSTRIALINFORMATION runs
                // ANCIENT to FUTURE, which is every wonder in the game. Every
                // shipped row starts at ANCIENT, so only the end ever varies.
                if self.query_memo.policy_reads_on.get()
                    || !player.policies.is_empty()
                    || !player.attached_modifiers.is_empty()
                    || self.player_pantheon_spec(pid).is_some()
                {
                    let era = self.wonder_era(wonder);
                    if era <= 1 {
                        bonus += self
                            .policy_effect(pid, crate::name!("classical_wonder_production_pct"))
                            / 100.0;
                        // Monument to the Gods rides the same window:
                        // MONUMENT_TO_THE_GODS_ANCIENTCLASSICALWONDER_MODIFIER is
                        // `MODIFIER_PLAYER_CITIES_ADJUST_WONDER_ERA_PRODUCTION`,
                        // Amount 15, StartEra ANCIENT, EndEra CLASSICAL, IsWonder 1
                        // — the identical StartEra/EndEra pair the policy cards
                        // above already reduce to `era <= 1`. Not in
                        // `Expansion2_RemoveData.xml`.
                        bonus += self.pantheon_effect(
                            pid,
                            crate::name!("ancient_classical_wonder_production_pct"),
                        ) / 100.0;
                    }
                    if era <= 3 {
                        bonus += self
                            .policy_effect(pid, crate::name!("renaissance_wonder_production_pct"))
                            / 100.0;
                    }
                }
                // COMMEMORATION_INDUSTRIAL_GA_INDUSTRIALINFORMATION.
                if self.dedication_active(pid, "heartbeat_of_steam")
                    && (4..=7).contains(&self.wonder_era(wonder))
                {
                    bonus += 0.10;
                }
                if self.has_ability(pid, "iteru") && self.map.tiles[pos].has_river() {
                    bonus += 0.15; // Egypt: Iteru (river cities)
                }
                if self.grants_city_state_unique_bonus(pid, "Brussels") {
                    bonus += 0.15;
                }
            }
            Some(Item::Project { project }) => {
                // ISS_TOP_TIER_SPACE_RACE_PRODUCTION and its bottom tier
                // check Projects.SpaceRace. Train Astronauts can earn a
                // Station medal, but it never receives this bonus.
                let race_project = Self::is_space_race_project(project.as_str());
                if race_project {
                    bonus += self.station_production_bonus(pid);
                }
                // A Spaceport alone grants no Production, at any speed.
                bonus += self.gov_effects(pid).project_production_pct / 100.0;
                if self.grants_city_state_unique_bonus(pid, "Hong Kong") {
                    bonus += 0.20;
                }
                if !player.governor_roster.is_empty()
                    && matches!(
                        project.as_str(),
                        "build_nuclear_device" | "build_thermonuclear_device"
                    )
                {
                    bonus += self.governor_effect(
                        pid,
                        cid,
                        crate::name!("nuclear_armament_production_pct"),
                    ) / 100.0;
                }
                // Rogue State: the four ROGUESTATE_*_PRODUCTION rows.
                if matches!(
                    project.as_str(),
                    "manhattan_project"
                        | "operation_ivy"
                        | "build_nuclear_device"
                        | "build_thermonuclear_device"
                ) {
                    bonus += self
                        .policy_effect(pid, crate::name!("nuclear_project_production_pct"))
                        / 100.0;
                }
                // Automated Workforce: ADJUST_ALL_PROJECTS_PRODUCTION.
                bonus += self.policy_effect(pid, crate::name!("project_production_pct")) / 100.0;
                if !self.active_congress_effects.is_empty() {
                    if self.congress_effect_active("public_works_program", "A", project) {
                        bonus += 1.0;
                    } else if self.congress_effect_active("public_works_program", "B", project) {
                        bonus -= 0.5;
                    }
                }
                // The Great People rows test `Projects.SpaceRace`, even at the
                // speeds where the older estimate above reads the district.
                if !player.counters.is_empty() && Self::is_space_race_project(project.as_str()) {
                    bonus += player
                        .counters
                        .get("great_person:space_race_production_pct")
                        .copied()
                        .unwrap_or(0) as f64
                        / 100.0;
                }
                if race_project {
                    if !player.governor_roster.is_empty() {
                        bonus += self.governor_effect(
                            pid,
                            cid,
                            crate::name!("space_project_production_pct"),
                        ) / 100.0;
                    }
                    if self.city_has_building_family(city, crate::name!("military_academy"))
                        || self.city_has_building_family(city, crate::name!("seaport"))
                    {
                        bonus += self
                            .policy_effect(pid, crate::name!("space_project_production_pct"))
                            / 100.0;
                    }
                }
                if !player.counters.is_empty() {
                    let completions = player
                        .counters
                        .get("tree_completions:future_tech")
                        .copied()
                        .unwrap_or(0) as f64;
                    if completions != 0.0 {
                        bonus += completions
                            * self.rules.techs["future_tech"]
                                .effects
                                .get("project_production_pct_per_completion")
                                .copied()
                                .unwrap_or(0.0)
                            / 100.0;
                    }
                }
            }
            Some(Item::Product { .. }) => {
                // Create New Product is a city project, so project modifiers
                // apply even though its resource identity is dynamic.
                bonus += self.gov_effects(pid).project_production_pct / 100.0;
            }
            _ => {}
        }
        if let Some(item) = item {
            bonus += self.leader_production_pct(pid, city, item) / 100.0;
        }
        // Other civilization percentages are declared in civs.json. Mali's
        // TRAIT_LESS_BUILDING_PRODUCTION scales the rate with item bonuses.
        // Under Limes a Castle at 12 Production earned 17 progress at t140
        // of civvis-t11-20261208T215049Z (12 x 2 x 0.7, rounded).
        let mut building_rate = 1.0;
        bonus += match item {
            Some(Item::Unit { unit }) | Some(Item::Formation { unit, .. }) => {
                let mut pct = self.civ_effect(pid, crate::name!("unit_production_pct"));
                if unit == "settler" {
                    pct += self.civ_effect(pid, crate::name!("settler_production_pct"));
                } else if unit == "military_engineer" {
                    pct += self.civ_effect(pid, crate::name!("military_engineer_production_pct"));
                }
                pct
            }
            Some(Item::Building { building }) => {
                let mut pct = self.civ_effect(pid, crate::name!("building_production_pct"));
                let industrial =
                    self.civ_effect(pid, crate::name!("industrial_zone_building_production_pct"));
                if industrial != 0.0
                    && self.rules.buildings[building]
                        .district
                        .is_some_and(|district| {
                            self.district_is_family(district, crate::name!("industrial_zone"))
                        })
                {
                    pct += industrial;
                }
                if pct != 0.0 && self.owns_civ_unique(pid, "Mali") {
                    building_rate += pct / 100.0;
                    0.0
                } else {
                    pct
                }
            }
            Some(Item::District { .. }) => {
                self.civ_effect(pid, crate::name!("district_production_pct"))
            }
            Some(Item::Wonder { .. }) => {
                self.civ_effect(pid, crate::name!("wonder_production_pct"))
            }
            _ => 0.0,
        } / 100.0;
        let kilwa_kind = match item {
            Some(Item::Unit { .. } | Item::Formation { .. }) => Some("militaristic"),
            Some(Item::Building { .. } | Item::District { .. } | Item::Wonder { .. }) => {
                Some("industrial")
            }
            _ => None,
        };
        if let Some(kind) = kilwa_kind {
            if (!city.wonders.is_empty() || self.cities.player_has_any_wonder(pid))
                && (city.wonder_works(&crate::name!("kilwa_kisiwani"))
                    || self
                        .empire_wonder_effect(pid, crate::name!("suzerain_type_empire_bonus_pct"))
                        != 0.0)
            {
                bonus += self.kilwa_type_bonus_pct(pid, city, kind) / 100.0;
            }
        }
        (1.0 + bonus) * building_rate
    }

    /// Combat Strength of any of `pid`'s land units while it is embarked.
    fn embarked_strength_of(&self, pid: usize) -> f64 {
        let era = self.player_era(pid).min(8);
        UnitPowerTable::get(&self.rules).era_embarked_strength[era]
    }

    pub fn unit_strength(&self, u: &Unit, defending: bool) -> f64 {
        let tables = embarkation::embark_unit_tables(&self.rules);
        if self.unit_is_embarked_at_with_tables(u, u.pos, tables) {
            // Embarked strength climbs the shipped era ladder: 10 in the
            // Ancient era up to 55 from the Atomic era on.
            return self.embarked_strength_of(u.owner)
                + self.unit_formation_bonus(u)
                + if defending {
                    self.ground_strength(u, u.pos)
                } else {
                    0.0
                };
        }
        let mut s = self.unit_unembarked_strength_with_tables(u, tables);
        if defending {
            // `unit_unembarked_strength` is the attack-side value, so the
            // attacking-only half of the government bonus comes back off.
            // FASCISM_ATTACK_BUFF carries FASCISM_REQUIREMENTS, a single
            // REQUIREMENT_PLAYER_IS_ATTACKING.
            struct DefendStrengthNames {
                gdr: Name,
                gdr_armor: Name,
                forest: Name,
                jungle: Name,
                marsh: Name,
            }
            static DEFEND_NAMES: std::sync::OnceLock<DefendStrengthNames> =
                std::sync::OnceLock::new();
            let dnames = DEFEND_NAMES.get_or_init(|| DefendStrengthNames {
                gdr: crate::name!("giant_death_robot"),
                gdr_armor: crate::name!("gdr_armor"),
                forest: crate::name!("forest"),
                jungle: crate::name!("jungle"),
                marsh: crate::name!("marsh"),
            });
            let owner = &self.players[u.owner];
            let power = UnitPowerTable::get(&self.rules);
            if owner
                .government
                .as_deref()
                .is_some_and(|gov| gov.len() == 7 && gov == "fascism")
            {
                s -= power.fascism_combat_strength;
            }
            s -= self.fascist_legacy_strength(u.owner);
            // GDR_ARMOR_DEFENSES requires the defender and a non-air
            // opponent (Expansion2_UnitPromotions.xml). Ground melee,
            // ranged and city shots use this defensive value; air strikes
            // against GDRs use their dedicated Anti-Air Strength instead.
            if u.kind == dnames.gdr && self.unit_modifier_grants_promotion(u, "gdr_armor_upgrade") {
                s += self.tree_effect(u.owner, dnames.gdr_armor).max(10.0);
            }
            s += self.ground_strength(u, u.pos);
            // `ADJUST_PER_LUXURY_ATTACK_MODIFIER`: Montezuma's is for attacks.
            if self.has_ability(u.owner, "gifts_for_the_tlatoani") {
                s -= self.empire_luxuries(u.owner) as f64;
            }
            s += 3.0 * u.fortify_turns.clamp(0, 2) as f64;
            if !u.promotions.is_empty() && !power.defend_promo_slot.is_empty() {
                let mut sums = [0.0; 4];
                for &p in &u.promotions {
                    let slot = power
                        .defend_promo_slot
                        .get(p.id() as usize)
                        .copied()
                        .unwrap_or(u8::MAX);
                    if slot != u8::MAX {
                        let row = power.defend_promo_rows[slot as usize];
                        sums[0] += row[0];
                        sums[1] += row[1];
                        sums[2] += row[2];
                        sums[3] += row[3];
                    }
                }
                s += sums[0];
                if sums[1] != 0.0 || sums[2] != 0.0 {
                    if let Some(idx) = self.map.tiles.index_of(u.pos) {
                        let tile = &self.map.tiles.values().as_slice()[idx];
                        if sums[1] != 0.0
                            && (self.city_by_pos.get_index(idx).is_some()
                                || self.gives_garrison_cover(tile))
                        {
                            s += sums[1];
                        }
                        if sums[2] != 0.0
                            && (tile.hills
                                || tile.feature.is_some_and(|f| {
                                    f == dnames.forest || f == dnames.jungle || f == dnames.marsh
                                }))
                        {
                            s += sums[2];
                        }
                    }
                }
                if sums[3] != 0.0 && u.linked_to.is_some() {
                    s += sums[3];
                }
            }
        }
        s
    }

    /// Whether `Action::Fortify` will be accepted for `u`. `pub(crate)` so the
    /// controllers can ask the engine instead of guessing: `fortify_or_stop`
    /// is the fleet's universal "nothing better to do" ending and used to
    /// issue the order for embarked units, Settlers, Builders and ships,
    /// which the engine refuses — 1,549 refused orders in one 150-turn
    /// six-player game, the largest single refusal category measured.
    pub(crate) fn unit_can_fortify(&self, u: &Unit) -> bool {
        let spec = &self.rules.units[u.kind];
        // Air units are military too, but their in-place operations are not
        // land fortification (native Bomber 9306133, T9 t170 and t171).
        // Two friendly land combat units stacked on one tile also cannot
        // fortify in Civ VI until the stack separates (`cannot_FORTIFY` on
        // stacked garrisons/fronts across 40 Deity games, 2026-12).
        spec.class == "military"
            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            && !self.is_embarked(u)
            && !self.unit_ids_at(u.pos).iter().any(|&other| {
                if other == u.id {
                    return false;
                }
                let other_unit = &self.units[&other];
                if other_unit.owner != u.owner {
                    return false;
                }
                let other_spec = &self.rules.units[other_unit.kind];
                other_spec.class == "military"
                    && !matches!(other_spec.domain.as_deref(), Some("sea" | "air"))
            })
            && !(u.owner == 0
                && !u.moved
                && !u.acted
                && self.host_unit_facts.get(&u.id).is_some_and(|facts| {
                    facts.fortify_denied_at == Some((self.turn, u.pos, u.kind))
                }))
    }

    /// The model-side Gold quote for buying a Granary in a newly founded city.
    ///
    /// Before a city exists the live host has no city-specific purchase menu to
    /// query. A fresh city has no district discount, buildings, queue, or
    /// production block, however, so its standard quote is exact once Pottery
    /// and the empire-wide purchase rules permit it. `None` is deliberately
    /// conservative when a future city could not have the Granary immediately.
    pub(crate) fn new_city_granary_gold_purchase_cost(&self, pid: usize) -> Option<f64> {
        let granary = crate::name!("granary");
        let spec = self.rules.buildings.get(&granary)?;
        let item = Item::Building { building: granary };
        let city_center = spec
            .district
            .is_none_or(|district| self.district_family(district) == "city_center");
        let unavailable = self.is_arena()
            || !self.unlocked(pid, &spec.tech, &spec.civic)
            || !spec.buildable
            || spec.purchase_only
            || !city_center
            || !spec.requires.is_empty()
            || !spec.requires_any.is_empty()
            || spec.wonder
            || spec.outer_defense > 0
            || spec.coastal
            || spec
                .effects
                .get("requires_river_city")
                .copied()
                .unwrap_or(0.0)
                > 0.0
            || spec
                .unique_to
                .as_deref()
                .is_some_and(|civ| !self.owns_civ_unique(pid, civ))
            || self.rules.buildings.values().any(|candidate| {
                candidate.replaces == Some(granary)
                    && candidate
                        .unique_to
                        .as_deref()
                        .is_some_and(|owner| self.owns_civ_unique(pid, owner))
            })
            || self.congress_effect_active("urban_development_treaty", "B", "city_center")
            || self.congress_effect_active("global_energy_treaty", "A", "granary");
        if unavailable {
            return None;
        }
        let discount = self
            .gov_effects(pid)
            .gold_purchase_discount_pct
            .clamp(0.0, 100.0);
        let cost = self.game_speed.scale(self.base_item_cost(&item));
        Some(Self::round_purchase_cost(
            cost * 4.0 * (1.0 - discount / 100.0),
        ))
    }

    pub(in crate::game) fn wonder_built_name(&self, name: Name) -> bool {
        let stamp = self.world_stamp();
        let mut cache = self.vision.borrow_mut();
        cache
            .wonders(stamp, || {
                let mut built: BTreeSet<Name> = BTreeSet::new();
                for city in self.cities.values() {
                    built.extend(city.wonders.keys().cloned());
                }
                for tile in self.map.tiles.values() {
                    if let Some(wonder) = &tile.wonder {
                        built.insert(*wonder);
                    }
                }
                built
            })
            .contains(&name)
    }

    pub fn wonder_built(&self, name: &str) -> bool {
        let stamp = self.world_stamp();
        let mut cache = self.vision.borrow_mut();
        cache
            .wonders(stamp, || {
                let mut built: BTreeSet<Name> = BTreeSet::new();
                for city in self.cities.values() {
                    built.extend(city.wonders.keys().cloned());
                }
                for tile in self.map.tiles.values() {
                    if let Some(wonder) = &tile.wonder {
                        built.insert(*wonder);
                    }
                }
                built
            })
            .iter()
            .any(|built| *built == name)
    }

    fn empire_building_sum(
        &self,
        pid: usize,
        f: impl Fn(&crate::rules::BuildingSpec) -> f64,
    ) -> f64 {
        self.cities.with_ids_for_owner(pid, |cids| {
            let mut total = 0.0;
            for &cid in cids {
                let c = &self.cities[&cid];
                for building in &c.buildings {
                    let value = f(&self.rules.buildings[building]);
                    if value != 0.0
                        && !c.pillaged_buildings.contains(building)
                        && self.building_district_is_active(c, building)
                    {
                        total += value;
                    }
                }
            }
            total
        })
    }

    fn city_building_effect(&self, city: &City, effect: impl crate::effect_map::EffectKey) -> f64 {
        if city.buildings.is_empty() {
            // Match empty `Iterator::sum::<f64>()` (`-0.0`) bit-for-bit.
            return -0.0;
        }
        let index = &self.rules.effect_index;
        let Some((&effect, ())) = index.buildings.get_key_value(effect) else {
            return 0.0;
        };
        let grant = |building: &Name| {
            let value = self.rules.buildings[building].effects.get_name(effect)?;
            (!city.pillaged_buildings.contains(building)
                && self.building_district_is_active(city, building))
            .then_some(value)
        };
        // Every workable plot asks about Palgum food. When only the Palgum
        // grants it, compare names before looking up any building specs.
        // Keep the city's order and multiplicity even for a projected roster.
        match index.sole_building.get_interned(effect) {
            Some(only) => city
                .buildings
                .iter()
                .filter(|b| *b == only)
                .filter_map(grant)
                .sum(),
            None => city.buildings.iter().filter_map(grant).sum(),
        }
    }

    #[inline]
    fn empire_wonder_effect(&self, pid: usize, effect: impl crate::effect_map::EffectKey) -> f64 {
        if !self.cities.player_has_any_wonder(pid) {
            return 0.0;
        }
        // No wonder in the ruleset grants anything towards this, so no
        // arrangement of built wonders can either — and the alternative is
        // walking every city in the world to reach that same zero.
        // A key the index holds comes back interned, for the scalar path.
        let Some((&effect_name, _)) = self.rules.effect_index.wonders.get_key_value(effect) else {
            return 0.0;
        };
        // The memo is deliberately guard-scoped. `QueryMemo` borrows the
        // world immutably, so a cached aggregate cannot survive a wonder
        // completion, capture, or raze and become stale. Outside a memo
        // scope, retain the old scalar path: one-off callers should not pay
        // to allocate a table for an answer they will read once.
        {
            let memo = self.query_memo.wonder_effects.borrow();
            match memo.as_ref() {
                None => {
                    return self
                        .cities
                        .values()
                        .filter(|city| city.owner == pid && !city.wonders.is_empty())
                        .flat_map(|city| city.working_wonders())
                        .map(|(wonder, _)| {
                            self.rules.wonders[wonder]
                                .effects
                                .get_name(effect_name)
                                .unwrap_or(0.0)
                        })
                        .sum();
                }
                Some(all) => {
                    if let Some(aggregate) = all.get(&pid) {
                        return aggregate.get(&effect_name).copied().unwrap_or(0.0);
                    }
                }
            }
        }

        // Keyed by interned name: every later read in the scope is a hash of
        // an integer, where a text key compared strings down a tree. Each
        // key's sum adds the same values in the same order either way.
        let mut aggregate = crate::fast_map::FastMap::<crate::name::Name, f64>::default();
        for city in self
            .cities
            .values()
            .filter(|city| city.owner == pid && !city.wonders.is_empty())
        {
            for (wonder, _) in city.working_wonders() {
                for (name, value) in self.rules.wonders[wonder].effects.iter_named() {
                    *aggregate.entry(name).or_default() += value;
                }
            }
        }
        let value = aggregate.get(&effect_name).copied().unwrap_or(0.0);
        self.query_memo
            .wonder_effects
            .borrow_mut()
            .as_mut()
            .expect("a wonder aggregate is built only inside a memo scope")
            .insert(pid, aggregate);
        value
    }

    /// Stock fuel conversion and emissions read from the power-plant data.
    /// `*_per_power` is fuel consumed per point of Power, while
    /// `co2_per_power` is the Gathering Storm emissions intensity.
    fn fuel_resource_profile(&self, resource: &str) -> Option<(&'static str, f64, f64, i32)> {
        let (plant, consumption_key, priority) = match resource {
            "coal" => ("coal_power_plant", "coal_per_power", 1),
            "oil" => ("oil_power_plant", "oil_per_power", 2),
            "uranium" => ("nuclear_power_plant", "uranium_per_power", 3),
            _ => return None,
        };
        let effects = &self.rules.buildings[plant].effects;
        let fuel_per_power = effects.get(consumption_key).copied().unwrap_or(0.0);
        let power_per_resource = effects.get("power_generated").copied().unwrap_or(0.0);
        let co2_per_power = effects.get("co2_per_power").copied().unwrap_or(0.0);
        if fuel_per_power <= 0.0 || power_per_resource <= 0.0 || co2_per_power < 0.0 {
            return None;
        }
        debug_assert!(
            (fuel_per_power * power_per_resource - 1.0).abs() <= 1e-9,
            "{plant} declares inconsistent fuel conversion"
        );
        Some((plant, power_per_resource, co2_per_power, priority))
    }

    fn city_wonder_effect(&self, city: &City, effect: &str) -> f64 {
        city.working_wonders()
            .map(|(wonder, _)| {
                self.rules.wonders[wonder]
                    .effects
                    .get(effect)
                    .copied()
                    .unwrap_or(0.0)
            })
            .sum()
    }

    pub(crate) fn encampment_can_strike(&self, city: &City) -> bool {
        city.encampment_hp > 0
            && city.encampment_wall_hp > 0
            && !city.encampment_pillaged
            && (!city.encampment_struck
                || city.encampment_extra_strikes_used
                    < self.governor_effect(city.owner, city.id, crate::name!("city_extra_strike"))
                        as i32)
    }

    pub fn available_techs(&self, pid: usize) -> Vec<Name> {
        let p = &self.players[pid];
        self.rules
            .techs
            .iter()
            .filter(|(t, s)| {
                (!p.techs.contains(*t) || s.repeatable)
                    && s.requires.iter().all(|r| p.techs.contains(&Name::new(r)))
            })
            .map(|(t, _)| *t)
            .collect()
    }

    pub fn available_civics(&self, pid: usize) -> Vec<Name> {
        let p = &self.players[pid];
        self.rules
            .civics
            .iter()
            .filter(|(c, s)| {
                (!p.civics.contains(*c) || s.repeatable)
                    && s.requires.iter().all(|r| p.civics.contains(&Name::new(r)))
            })
            .map(|(c, _)| *c)
            .collect()
    }

    /// Gathering Storm scoring, per the Civilopedia Score/Time rules:
    /// 3/civic, 5/city, 2/district that takes a population slot (4 if unique,
    /// `city_district_score`), 1/building with wonders among them, 1/Citizen,
    /// 5/Great Person, 10 for founding a religion + 2 per foreign city
    /// following it, 2/technology, 15/wonder, plus Era Score. Units and
    /// population multipliers are deliberately absent — they score nothing
    /// in the shipped game.
    pub fn score(&self, pid: usize) -> i64 {
        if let Some(score) = self.observed_score.get(&pid) {
            return (*score).max(0);
        }
        self.score_parts(pid).iter().sum()
    }

    /// Civ 6 score ranking: total first, then the shipped tiebreaker chain
    /// (civics, cities, districts, Population, Great People, religion,
    /// technologies, wonders). Higher is better on every key.
    pub fn score_rank_key(&self, pid: usize) -> (i64, [i64; 9]) {
        let parts = self.score_parts(pid);
        (self.score(pid), parts)
    }

    /// The stock team score is the sum of every member civilization's score;
    /// the category vector is summed as well so the ordinary tiebreak chain
    /// remains deterministic between tied teams.
    pub fn team_score_rank_key(&self, pid: usize) -> (i64, [i64; 9]) {
        let mut parts = [0_i64; 9];
        let mut score = 0_i64;
        for member in self.team_members(pid) {
            score += self.score(member);
            let member_parts = self.score_parts(member);
            for (total, value) in parts.iter_mut().zip(member_parts) {
                *total += value;
            }
        }
        (score, parts)
    }

    /// The rating a unit adds to [`Game::military_power`]: the stronger of
    /// its melee and ranged strength, as the live host counts it. A siege
    /// unit's bombard is left out, as the host's unit rows report no ranged
    /// strength for one (Catapult, Trebuchet and Bombard read 0).
    pub(crate) fn unit_military_strength(spec: &crate::rules::UnitSpec) -> f64 {
        spec.strength.max(spec.ranged_strength)
    }

    /// A player's military strength, read the way the live host's World
    /// Rankings figure is (the `military` this seat's AI is handed for every
    /// player it has met): each unit's stronger rating (melee or ranged), its
    /// corps or army bonus, scaled by its health, plus a share of the
    /// treasury ([`MILITARY_TREASURY_SHARE`]).
    ///
    /// Fitted on live 6-player Deity games, 2026-12-08..15, against our own
    /// seat's host figure on 2,173 turns: the melee-only sum this used to be
    /// missed it by a median 15.6% (within 5% on 10% of turns); the stronger
    /// rating with corps and army bonuses and the treasury share misses by
    /// 1.8% (within 5% on 70%). An Archer counts 25, not 15.
    /// Where the host reports a figure (live), the larger of it and this sum
    /// is read, as before.
    pub fn military_power(&self, pid: usize) -> f64 {
        let power_table = UnitPowerTable::get(&self.rules);
        let represented = self.units.with_owner_ids(pid, |uids| {
            let mut sum = 0.0;
            for &uid in uids {
                let u = &self.units[&uid];
                let base = power_table
                    .military_strength
                    .get(u.kind.id() as usize)
                    .copied()
                    .unwrap_or_else(|| Self::unit_military_strength(&self.rules.units[u.kind]));
                let bonus = if u.formation == 0 {
                    0.0
                } else {
                    self.unit_formation_bonus(u)
                };
                sum += (base + bonus) * u.hp as f64 / 100.0;
            }
            sum
        });
        let treasury = self
            .players
            .get(pid)
            .map_or(0.0, |player| player.gold.max(0.0) * MILITARY_TREASURY_SHARE);
        let represented = represented + treasury;
        self.observed_military_power
            .get(&pid)
            .copied()
            .unwrap_or(0.0)
            .max(0.0)
            .max(represented)
    }

    /// Fielded ground strength. The host reports only one military total, so
    /// a navy cannot be removed reliably from `observed_military_power`.
    /// Use our complete unit roster when sizing a land campaign instead.
    pub fn land_military_power(&self, pid: usize) -> f64 {
        let power_table = UnitPowerTable::get(&self.rules);
        self.units.with_owner_ids(pid, |uids| {
            let mut sum = 0.0;
            for &uid in uids {
                let unit = &self.units[&uid];
                let id = unit.kind.id() as usize;
                let (base, is_land) = if id < power_table.strength.len() {
                    (power_table.strength[id], power_table.is_land[id])
                } else {
                    let spec = &self.rules.units[unit.kind];
                    (
                        spec.strength,
                        !matches!(spec.domain.as_deref(), Some("sea" | "air")),
                    )
                };
                if !is_land {
                    continue;
                }
                let bonus = if unit.formation == 0 {
                    0.0
                } else {
                    self.unit_formation_bonus(unit)
                };
                sum += (base + bonus) * unit.hp as f64 / 100.0;
            }
            sum
        })
    }

    #[inline]
    fn unlocked(&self, pid: usize, tech: &Option<Name>, civic: &Option<Name>) -> bool {
        match (tech, civic) {
            (None, None) => true,
            (Some(t), None) => self.has_tech(pid, *t),
            (None, Some(c)) => self.has_civic(pid, *c),
            (Some(t), Some(c)) => {
                let bits = self.player_tech_civic_bits(pid);
                self.has_tech_with_bits(pid, bits, *t) && self.has_civic_with_bits(pid, bits, *c)
            }
        }
    }

    /// Whose borders a tile is inside, if anybody's.
    fn tile_owner(&self, position: Pos) -> Option<usize> {
        self.map
            .get(position)?
            .owner_city
            .and_then(|city| self.cities.get(&city))
            .map(|city| city.owner)
    }

    /// The city-states this player is suzerain of. Suzerainty does not depend
    /// on which resource is being counted, so a caller sweeping every resource
    /// works it out once rather than re-deciding every city-state's patron for
    /// each luxury in the ruleset.
    fn suzerained_minors(&self, pid: usize) -> Vec<usize> {
        self.players
            .iter()
            .filter(|player| player.is_city_state() && self.suzerain_of(player.id) == Some(pid))
            .map(|player| player.id)
            .collect()
    }

    /// The seat whose flag stands on this tile, if one does.
    pub fn arena_flag_holder(&self, pos: Pos) -> Option<usize> {
        self.arena_flags
            .iter()
            .find(|(_, at)| **at == pos)
            .map(|(owner, _)| *owner)
    }

    /// Whether these two seats are the same side of a battle — the same
    /// seat, or two seats sharing a team. Teammates cannot take each other's
    /// flag any more than a side can take its own.
    fn same_side(&self, first: usize, second: usize) -> bool {
        first == second || self.same_team(first, second)
    }

    /// The flag this seat is trying to take: the nearest one that is not its
    /// own side's, measured from `from`. `None` on any battle without flags,
    /// and once every enemy flag is gone.
    pub fn arena_enemy_flag(&self, pid: usize, from: Pos) -> Option<Pos> {
        self.arena_flags
            .iter()
            .filter(|(owner, _)| !self.same_side(**owner, pid))
            .map(|(_, at)| *at)
            .min_by_key(|at| (self.wdist(from, *at), *at))
    }

    /// A height table sized to this map, for one visibility sweep.
    ///
    /// ★★ EVERY RAY AGAIN, EVERY TURN. Its stamp keys the per-unit ray cache
    /// (`VisionCache`), and was `world_stamp`: the tile epoch, which moves on
    /// any write to any tile (a road, a farm, a border), and the turn. So
    /// every stationary unit's ray was cast afresh each turn and after each
    /// improvement anywhere. A ray reads the sight geometry and nothing
    /// else, which is what `vision_geometry_stamp` folds and what the sight
    /// frames are already reused on; the ray's own key holds the viewer's
    /// tile, sight, height, woods and flight.
    fn height_field(&self) -> HeightField {
        HeightField::for_map(self.vision_geometry_stamp(), self.map.tiles.len())
    }

    /// Strongest same-owner support aura on this unit's tile or an adjacent
    /// tile. Effects of the same family do not stack, so a maximum also
    /// handles a Medic beside a Supply Convoy or a Balloon beside a Drone.
    fn adjacent_support_effect(&self, unit: &Unit, effect: &str) -> f64 {
        self.adjacent_support_effect_at(unit.owner, unit.pos, effect)
    }

    pub(super) fn adjacent_support_effect_at(&self, owner: usize, pos: Pos, effect: &str) -> f64 {
        let mask = self.units.support_owners_mask(&self.rules);
        let bit = if owner < 63 {
            1u64 << owner
        } else {
            1u64 << 63
        };
        if mask & bit == 0 {
            return 0.0;
        }
        let vis = UnitVisionTable::get(&self.rules);
        // The tile and its neighbours, without building the disk's Vec; the
        // max of the effects is the same whatever order they arrive in.
        std::iter::once(pos)
            .chain(self.nbrs(pos))
            .flat_map(|position| self.unit_ids_at(position))
            .filter(|other| self.units[other].owner == owner)
            .filter_map(|other| {
                let kind = self.units[other].kind;
                vis.is_support(kind).then(|| {
                    self.rules.units[kind]
                        .effects
                        .get(effect)
                        .copied()
                        .unwrap_or(0.0)
                })
            })
            .fold(0.0, f64::max)
    }

    /// Strongest aura supplied by any adjacent same-owner unit. Unlike the
    /// support-only family above, unique-unit formation bonuses such as the
    /// Tagma's apply from an ordinary military unit and never to itself.
    fn adjacent_friendly_unit_effect(&self, unit: &Unit, effect: &str) -> f64 {
        std::iter::once(unit.pos)
            .chain(self.nbrs(unit.pos))
            .flat_map(|position| self.unit_ids_at(position))
            .filter(|other| **other != unit.id && self.units[other].owner == unit.owner)
            .map(|other| {
                self.rules.units[self.units[other].kind]
                    .effects
                    .get(effect)
                    .copied()
                    .unwrap_or(0.0)
            })
            .fold(0.0, f64::max)
    }

    /// Taxis scales with converted Holy Cities, including an enemy founder's
    /// Holy City after it adopts Byzantium's founded religion.
    fn taxis_holy_city_strength(&self, pid: usize) -> f64 {
        if !self.has_ability(pid, "taxis") {
            return 0.0;
        }
        let Some(religion) = self.players[pid].religion.as_deref() else {
            return 0.0;
        };
        let converted = self
            .players
            .iter()
            .filter_map(|player| player.holy_city)
            .filter_map(|city| self.cities.get(&city))
            .filter(|city| self.city_religion(city) == Some(religion))
            .count() as f64;
        converted * self.civ_effect(pid, crate::name!("holy_city_combat_strength"))
    }

    /// Aircraft rebase up to twice their printed Movement. This deliberately
    /// differs from operational attack range (and from range promotions).
    pub fn air_rebase_range(&self, uid: u32) -> i32 {
        self.units
            .get(&uid)
            .filter(|unit| self.rules.units[unit.kind].domain.as_deref() == Some("air"))
            .map(|unit| (self.rules.units[unit.kind].moves * 2.0).floor() as i32)
            .unwrap_or(0)
    }

    fn can_air_patrol_at(&self, pid: usize, pos: Pos) -> bool {
        let territory_owner = self
            .map
            .get(pos)
            .and_then(|tile| tile.owner_city)
            .and_then(|city| self.cities.get(&city).map(|city| city.owner));
        territory_owner.is_none_or(|owner| owner == pid) && !self.enemy_combat_target_at(pid, pos)
    }

    /// An owned copy of the current frame, for a caller that genuinely needs
    /// one to mutate or move independently of the engine's cache. Every
    /// production call site turned out to be a pure read and now takes
    /// [`Self::player_vision_frame`] instead; this stays for tests that want
    /// an owned snapshot without depending on the `Arc`.
    #[cfg(test)]
    pub(crate) fn player_vision_now(&self, pid: usize) -> TileBits {
        self.player_vision_frame(pid).as_ref().clone()
    }

    #[inline]
    pub(crate) fn sees(&self, visible: &TileBits, pos: Pos) -> bool {
        self.map
            .tiles
            .index_of(pos)
            .is_some_and(|index| visible.contains(index))
    }

    /// Whether one tile is currently in a player's sight.
    pub fn player_can_see(&self, pid: usize, pos: Pos) -> bool {
        self.sees(&self.player_vision_frame(pid), pos)
    }

    fn player_vision(&self, heights: &mut HeightField, pid: usize) -> TileBits {
        // An arena is a field, and by default both commanders can see all of
        // it.
        //
        // A Tactics battle is meant to be a test of what each side does with
        // what is in front of it, not of who finds the other first — and a
        // fogged arena is not even that. Both armies are set down out of each
        // other's sight, neither has a city to march on or a border to
        // trespass, and the objective each side would advance toward is an
        // enemy it cannot see; measured, both sides simply stood in their own
        // deployment bands for five hundred turns and the clock decided it.
        // Lifting the fog is symmetric — it is the rule of the arena, not a
        // handicap given to one side.
        //
        // That is the default rather than the rule: `tactics.fog` is the
        // deliberate mode the comment above used to leave for later, and it
        // simply declines the shortcut so the field is scouted the way a world
        // is. It is symmetric in the same way — both sides are fogged or
        // neither is.
        if self.is_arena() && !self.tactics.fog {
            return TileBits::all(self.map.tiles.len());
        }
        let mut visible = self.with_visibility_viewers(pid, |viewers| {
            let mut iter = viewers.iter().copied();
            let Some(first) = iter.next() else {
                return TileBits::with_capacity(self.map.tiles.len());
            };
            let mut visible = self.base_player_visibility(heights, first);
            for viewer in iter {
                self.union_base_player_visibility(&mut visible, heights, viewer);
            }
            visible
        });
        // What the HOST says this seat can see, added to what we derive. See
        // [`Game::host_observed`]: the derivation runs on a reconstructed map and
        // loses ground the export was explicit about, and the tactical layer reads
        // this answer to decide whether an enemy may be engaged at all.
        //
        // Seat 0 only, because that is the one seat a mirrored game reconstructs
        // and the only one the set is ever populated for. An ordinary CIVVIS game
        // leaves it empty, so this loop does not run.
        if pid == MIRRORED_SEAT && !self.host_observed.is_empty() {
            for pos in self.host_observed.iter() {
                if let Some(index) = self.map.tiles.index_of(*pos) {
                    visible.insert(index);
                }
            }
        }
        visible
    }

    /// Make a branch for a read-and-discard simulation.
    ///
    /// Search branches never publish an observation, and nobody reads their
    /// explored ground, contacts, fog memory, or mid-turn war narration. The
    /// branch therefore keeps the complete rule state but suppresses those
    /// observer-only updates in addition to disabling their retained ledgers.
    /// Its derived caches are reset or shared cheaply by `Game::clone`, so a
    /// disposable branch starts paying only for work its hypothetical actions
    /// actually ask for.
    pub fn speculative_clone(&self) -> Self {
        let mut branch = self.clone();
        branch.track_fog_memory = false;
        branch.track_war_ledger = false;
        branch.visibility_suppressed = true;
        branch.visibility_batch = VisibilityBatch::default();
        // Search branches never publish an observation or movement trail, so
        // drop the shared trail ledger here instead of letting the first
        // hypothetical move deep-clone up to 512 trails through `Arc::make_mut`.
        branch.chronicle.unit_move_trails = Default::default();
        branch
    }

    /// Mark this world as simultaneous-planning scaffolding (or ordinary,
    /// with [`PlanningRole::Off`]). Only the simultaneous driver calls this,
    /// and only on worlds it will discard; a committed game never carries a
    /// role. See [`PlanningRole`] for what each role elides.
    pub fn set_planning_role(&mut self, role: PlanningRole) {
        self.planning_role = role;
    }

    /// A standing Encampment remains a combat target at zero HP until a
    /// melee unit enters and pillages it, like a depleted City Center.
    /// Every fort's combat presence is `defending_district_at`; this reads the
    /// Encampment alone, for the siege readers keyed to its legacy fields.
    pub(crate) fn encampment_at(&self, pos: Pos) -> Option<u32> {
        let tile = self.map.get(pos)?;
        if !tile
            .district
            .is_some_and(|district| self.district_is_family(district, crate::name!("encampment")))
        {
            return None;
        }
        let cid = tile.owner_city?;
        let city = self.cities.get(&cid)?;
        (!city.encampment_pillaged).then_some(cid)
    }

    /// Exchange two adjacent units of one player.
    ///
    /// Civilization VI offers this wherever a unit's move would end on a
    /// friendly unit of its own stacking layer, and it is the reason that rule
    /// costs a front line nothing: a damaged unit trades places with the
    /// healthy one behind it without either leaving the line. Both units move,
    /// so both pay the entry cost of the tile they take and both lose
    /// fortification — a swap is two steps, never a free reposition. See
    /// [`Game::entry_at`] for the stacking rule itself and `docs/MOVEMENT.md`
    /// for the whole of it.
    fn do_swap(&mut self, pid: usize, uid: u32, other: u32) -> Result<(), String> {
        if uid == other {
            return Err("a unit cannot swap with itself".into());
        }
        let from = self.own_unit(pid, uid)?.pos;
        let to = self.own_unit(pid, other)?.pos;
        if self.wdist(from, to) != 1 {
            return Err("units are not adjacent".into());
        }
        if self.units[&uid].linked_to.is_some() || self.units[&other].linked_to.is_some() {
            // A linked escort moves as one unit with its charge; exchanging
            // half of a formation is a different question from this one.
            return Err("a linked unit cannot swap".into());
        }
        let (mover_kind, peer_kind) = (self.units[&uid].kind, self.units[&other].kind);
        if !self.shares_stacking_layer(&self.rules.units[mover_kind], &self.rules.units[peer_kind])
        {
            // Nothing to exchange: units on different layers already share a
            // tile, so the mover may simply move.
            return Err("those units do not share a stacking layer".into());
        }
        if [from, to].iter().any(|pos| {
            self.unit_ids_at(*pos)
                .iter()
                .any(|id| self.rules.units[self.units[id].kind].domain.as_deref() == Some("air"))
        }) {
            // Based aircraft belong to the tile, not to the unit carrying
            // them, and a swap would leave them under somebody else.
            return Err("a tile with based aircraft cannot swap".into());
        }
        // Each half is an ordinary crossing step onto the other's tile: the
        // layer it would contend for is the one being vacated in the same
        // action, and everything else — cost, zone of control, cliffs,
        // borders, a hostile city — binds exactly as it does for a move.
        if !self.can_move_step(uid, to, false) || !self.can_move_step(other, from, false) {
            return Err("invalid swap".into());
        }
        let mover_cost = self.unit_step_cost(uid, from, to);
        let peer_cost = self.unit_step_cost(other, to, from);
        for id in [uid, other] {
            self.units.update_in_place(&id, |unit| {
                unit.fortified = false;
                unit.fortify_turns = 0;
                unit.acted = true;
                unit.moved = true;
            });
        }
        self.relocate(uid, to);
        self.relocate(other, from);
        for (id, cost, arrived) in [(uid, mover_cost, to), (other, peer_cost, from)] {
            let cap = self.unit_max_moves_at(id, arrived);
            self.units.update_in_place(&id, |unit| {
                unit.moves_left = (unit.moves_left - cost).max(0.0).min(cap);
            });
        }
        for (id, arrived) in [(uid, to), (other, from)] {
            if self.formation_enters_enemy_zoc(id, arrived) {
                self.stop_unit_by_zoc(id);
            }
        }
        self.record_move_step(pid, uid, from, to);
        self.record_move_step(pid, other, to, from);
        Ok(())
    }

    fn do_move_to(&mut self, pid: usize, uid: u32, to: Pos) -> Result<(), String> {
        if self.own_unit_ref(pid, uid)?.moves_left <= 0.0 {
            return Err("no moves left".into());
        }
        let path = self
            .path_to(uid, to)
            .ok_or_else(|| "unreachable".to_string())?;
        if path.is_empty() {
            return Err("already there".into());
        }
        // ★★★★★ THE ONE ACTION THAT MAY CROSS OUR OWN UNITS, AND THE ONE
        // PLACE THE "NEVER END STACKED" RULE HAS TO BE ENFORCED RATHER THAN
        // CHECKED. `path_to` proves the destination is stoppable, but a walk
        // can still stop short: it floods on this unit alone, so a linked
        // escort's own legality can refuse a step, and a fresh unit's
        // one-free-step allowance can run the budget out. Anchoring on the
        // last hex the unit could legally be *left* on turns a truncated walk
        // into a legal position instead of an illegal stack.
        let last = path.len() - 1;
        let mut anchor = self.units[&uid].pos;
        for (index, step) in path.into_iter().enumerate() {
            if self
                .units
                .get(&uid)
                .map(|x| x.moves_left <= 0.0)
                .unwrap_or(true)
            {
                break;
            }
            if self.do_move_step(pid, uid, step, index == last).is_err() {
                break; // out of MP or stopped by ZOC mid-path
            }
            if self.pair_can_stop(uid, step) {
                anchor = step;
            }
        }
        if let Some(at) = self.units.get(&uid).map(|unit| unit.pos) {
            if at != anchor && !self.pair_can_stop(uid, at) {
                // All of them go back: a balloon left behind stood on another
                // unit, still linked to cavalry that was a tile away.
                for member in self.company_of(uid) {
                    self.relocate(member, anchor);
                }
                let peer = self.units[&uid].linked_to;
                for walker in std::iter::once(uid).chain(peer) {
                    self.units.update_in_place(&walker, |unit| {
                        // It spent this turn's movement on the attempt either way,
                        // and a walk that reaches here has already paid for the
                        // tiles it crossed. Zero rather than restored, so no
                        // truncated crossing can hand movement back.
                        unit.moves_left = 0.0;
                    });
                }
            }
        }
        Ok(())
    }

    // -------------------------------------------------- loyalty & governors

    /// Governor titles come from civic milestones and completed districts
    /// such as the Government Plaza.
    pub fn governor_titles(&self, pid: usize) -> usize {
        let civics: usize = self.players[pid]
            .civics
            .iter()
            .filter_map(|civic| self.rules.civics.get(civic))
            .map(|spec| spec.governor_title)
            .sum();
        civics
            + self.players[pid]
                .counters
                .get("district_governor_titles")
                .copied()
                .unwrap_or(0)
                .max(0) as usize
    }

    pub fn governor_titles_available(&self, pid: usize) -> usize {
        self.governor_titles(pid)
            .saturating_sub(self.players[pid].governor_titles_spent)
    }

    pub fn available_governor_promotions(&self, pid: usize, governor: &str) -> Vec<Name> {
        if pid >= self.players.len() || self.governor_titles_available(pid) == 0 {
            return Vec::new();
        }
        let Some(state) = self.players[pid].governor_roster.get(governor) else {
            return Vec::new();
        };
        let Some(spec) = self.rules.governors.get(governor) else {
            return Vec::new();
        };
        spec.promotions
            .iter()
            .filter(|(name, promotion)| {
                !state.promotions.contains(*name)
                    && (promotion.requires.is_empty()
                        || promotion
                            .requires
                            .iter()
                            .any(|required| state.promotions.iter().any(|held| *held == *required)))
            })
            .map(|(name, _)| Name::new(name))
            .collect()
    }

    /// The city an established Governor holds, if that Governor is established
    /// at all.
    ///
    /// Deciding a city-state's patron asks this of every major, and war checks
    /// go through that, so it runs hundreds of millions of times in a long
    /// game. Both questions — whether, and where — are answered from one
    /// lookup rather than from two of the same one.
    fn established_governor_at(
        &self,
        pid: usize,
        governor: impl crate::specmap::SpecKey,
    ) -> Option<u32> {
        let (governor_name, state) = self
            .players
            .get(pid)?
            .governor_roster
            .get_key_value(governor)?;
        self.established_roster_governor(pid, *governor_name, state)
    }

    /// [`Game::established_governor_at`] for a roster entry already in hand.
    ///
    /// ★ The roster walks (`governor_effect`, `city_has_established_governor`)
    /// held each entry and passed its name on as text, to be hashed and
    /// found in the same roster again; `governor_effect` is asked for every
    /// tile a city works. A roster holds each governor once, so the entry in
    /// hand is the one that lookup found.
    fn established_roster_governor(
        &self,
        pid: usize,
        governor: Name,
        state: &GovernorState,
    ) -> Option<u32> {
        let city_id = state.city?;
        if self.turn < state.disabled_until {
            return None;
        }
        let spec = self.rules.governors.get_interned(governor)?;
        if self.turn < state.assigned_turn + self.governor_establishment_turns(spec.establish_turns)
        {
            return None;
        }
        let city_owner = self.cities.get(&city_id)?.owner;
        // Capturing or razing a Governor's city displaces that Governor. Amani
        // is the one exception to domestic ownership because she may be
        // assigned to a living city-state. Validate this here as well as at
        // assignment time so old saves with a stale city id cannot reactivate
        // an aura or panic a turn after the city is gone.
        let valid_assignment = city_owner == pid
            || (governor == crate::name!("amani") && self.players[city_owner].is_city_state());
        valid_assignment.then_some(city_id)
    }

    #[cfg(test)]
    fn governor_established(&self, pid: usize, governor: &str) -> bool {
        self.established_governor_at(pid, governor).is_some()
    }

    fn established_governor_city(
        &self,
        pid: usize,
        governor: impl crate::specmap::SpecKey,
    ) -> Option<u32> {
        self.established_governor_at(pid, governor)
    }

    fn amani_city_state_for_effect(&self, pid: usize, effect: &str) -> Option<(u32, usize)> {
        let city_id = self.established_governor_city(pid, crate::name!("amani"))?;
        let city = self.cities.get(&city_id)?;
        (self.players[city.owner].is_city_state()
            && self.governor_effect(pid, city_id, effect) > 0.0)
            .then_some((city_id, city.owner))
    }

    #[inline]
    pub(crate) fn governor_effect(
        &self,
        pid: usize,
        cid: u32,
        effect: impl crate::effect_map::EffectKey,
    ) -> f64 {
        let roster = &self.players[pid].governor_roster;
        if roster.is_empty() {
            // Match empty `Iterator::sum::<f64>()` (`-0.0`) bit-for-bit.
            return -0.0;
        }
        self.governor_effect_nonempty(pid, cid, effect)
    }

    #[inline(never)]
    fn governor_effect_nonempty(
        &self,
        pid: usize,
        cid: u32,
        effect: impl crate::effect_map::EffectKey,
    ) -> f64 {
        let roster = &self.players[pid].governor_roster;
        let mut resolved_effect: Option<Name> = None;
        let mut table_opt: Option<&GovernorEffectTable> = None;
        let mut total = -0.0;
        for (&governor, state) in roster.iter() {
            if state.city != Some(cid) {
                continue;
            }
            let effect_name = match resolved_effect {
                Some(name) => name,
                None => {
                    let Some((&name, _)) = self.rules.effect_index.governors.get_key_value(effect)
                    else {
                        return 0.0;
                    };
                    resolved_effect = Some(name);
                    name
                }
            };
            if self.turn < state.disabled_until {
                continue;
            }
            let table = *table_opt.get_or_insert_with(|| GovernorEffectTable::get(&self.rules));
            let Some(establish_turns) = table
                .establish_turns
                .get(governor.id() as usize)
                .copied()
                .filter(|&turns| turns != u32::MAX)
            else {
                continue;
            };
            if self.turn < state.assigned_turn + self.governor_establishment_turns(establish_turns)
            {
                continue;
            }
            let Some(city_owner) = self.cities.owner_of(cid) else {
                continue;
            };
            let valid_assignment = city_owner == pid
                || (governor == crate::name!("amani") && self.players[city_owner].is_city_state());
            if !valid_assignment {
                continue;
            }
            let Some(src) = table.source_for(effect_name, governor) else {
                // Match `0.0 + (-0.0)` = `+0.0` for an active governor without this effect.
                total += 0.0;
                continue;
            };
            let mut promoted = -0.0;
            if !state.promotions.is_empty() && !src.promos.is_empty() {
                for (promotion, val) in &src.promos {
                    if state.promotions.contains(promotion.as_ref()) {
                        promoted += *val;
                    }
                }
            }
            total += src.base + promoted;
        }
        total
    }

    /// Whether completing a Settler in this city consumes one population.
    ///
    /// Production and purchase completion must use the same governor-aware
    /// rule, and AI estimators need that contract when pricing a Settler as a
    /// coupled investment. Keeping the decision here prevents those paths
    /// from drifting apart as governor promotions evolve.
    pub fn settler_consumes_population(&self, pid: usize, cid: u32) -> bool {
        self.governor_effect(pid, cid, crate::name!("settler_no_population")) <= 0.0
    }

    /// `Units.PrereqPopulation`, which is 2 for the Settler and the Janissary
    /// and unset for the rest: a city of one Citizen trains neither.
    pub(crate) fn unit_needs_two_citizens(&self, unit: Name) -> bool {
        unit == crate::name!("settler")
            || self.rules.units.get_interned(unit).is_some_and(|spec| {
                spec.effects
                    .get_name(crate::name!("needs_two_citizens"))
                    .is_some_and(|needs| needs > 0.0)
            })
    }

    fn sync_governor_cities(&mut self, pid: usize) {
        let mut cities: Vec<u32> = self.players[pid]
            .governor_roster
            .values()
            .filter_map(|state| state.city)
            .filter(|cid| self.cities.get(cid).is_some_and(|city| city.owner == pid))
            .collect();
        cities.sort_unstable();
        cities.dedup();
        self.players[pid].governors = cities;
    }

    fn do_appoint_governor(&mut self, pid: usize, governor: &str, cid: u32) -> Result<(), String> {
        if !self.rules.governors.contains_key(governor)
            || self.players[pid].governor_roster.contains_key(governor)
            || self.governor_titles_available(pid) == 0
        {
            return Err("governor cannot be appointed".into());
        }
        let city = self
            .cities
            .get(&cid)
            .ok_or_else(|| "no such city".to_string())?;
        let foreign_amani = governor == "amani"
            && self.players[city.owner].is_minor
            && !self.is_at_war(pid, city.owner);
        if city.owner != pid && !foreign_amani {
            return Err("governor cannot be assigned to that city".into());
        }
        for state in self.players[pid].governor_roster.values_mut() {
            if state.city == Some(cid) {
                state.city = None;
            }
        }
        self.players[pid].governor_roster.insert(
            governor.to_string(),
            GovernorState {
                city: Some(cid),
                assigned_turn: self.turn,
                disabled_until: 0,
                promotions: BTreeSet::new(),
            },
        );
        self.players[pid].governor_titles_spent += 1;
        self.sync_governor_cities(pid);
        if self.players[pid].governor_roster.len() == self.rules.governors.len() {
            self.first_historic_moment(
                pid,
                "all_governors_appointed",
                Some("MOMENT_GOVERNOR_ALL_APPOINTED_FIRST"),
                None,
            );
        }
        Ok(())
    }

    fn do_reassign_governor(&mut self, pid: usize, governor: &str, cid: u32) -> Result<(), String> {
        let city = self
            .cities
            .get(&cid)
            .ok_or_else(|| "no such city".to_string())?;
        let foreign_amani = governor == "amani"
            && self.players[city.owner].is_minor
            && !self.is_at_war(pid, city.owner);
        if city.owner != pid && !foreign_amani {
            return Err("governor cannot be assigned to that city".into());
        }
        if !self.players[pid].governor_roster.contains_key(governor) {
            return Err("governor has not been appointed".into());
        }
        if self.turn < self.players[pid].governor_roster[governor].disabled_until {
            return Err("governor is neutralized".into());
        }
        for (name, state) in self.players[pid].governor_roster.iter_mut() {
            if name != governor && state.city == Some(cid) {
                state.city = None;
            }
        }
        let state = self.players[pid].governor_roster.get_mut(governor).unwrap();
        if state.city == Some(cid) {
            return Err("governor is already assigned there".into());
        }
        state.city = Some(cid);
        state.assigned_turn = self.turn;
        state.disabled_until = 0;
        self.sync_governor_cities(pid);
        Ok(())
    }

    fn do_promote_governor(
        &mut self,
        pid: usize,
        governor: &str,
        promotion: &str,
    ) -> Result<(), String> {
        if self.governor_titles_available(pid) == 0 {
            return Err("no free Governor Titles".into());
        }
        let spec = self
            .rules
            .governors
            .get(governor)
            .and_then(|governor| governor.promotions.get(promotion))
            .ok_or_else(|| "no such governor promotion".to_string())?;
        let state = self.players[pid]
            .governor_roster
            .get(governor)
            .ok_or_else(|| "governor has not been appointed".to_string())?;
        if state.promotions.contains(promotion)
            || (!spec.requires.is_empty()
                && !spec
                    .requires
                    .iter()
                    .any(|required| state.promotions.iter().any(|held| *held == *required)))
        {
            return Err("governor promotion unavailable".into());
        }
        self.players[pid]
            .governor_roster
            .get_mut(governor)
            .unwrap()
            .promotions
            .insert(promotion.to_string());
        self.players[pid].governor_titles_spent += 1;
        let fully_promoted = self.players[pid]
            .governor_roster
            .get(governor)
            .is_some_and(|state| {
                self.rules.governors[governor]
                    .promotions
                    .keys()
                    .all(|promotion| state.promotions.contains(promotion))
            });
        if fully_promoted {
            self.first_historic_moment(
                pid,
                "governor_fully_promoted",
                Some("MOMENT_GOVERNOR_FULLY_PROMOTED_FIRST"),
                None,
            );
        }
        Ok(())
    }

    fn do_assign_governor(&mut self, pid: usize, cid: u32) -> Result<(), String> {
        let governor = self
            .rules
            .governors
            .keys()
            .find(|governor| !self.players[pid].governor_roster.contains_key(governor))
            .cloned()
            .ok_or_else(|| "all governors have been appointed".to_string())?;
        self.do_appoint_governor(pid, governor.as_str(), cid)
    }

    pub(crate) fn emergency_war_pair(&self, first: usize, second: usize) -> bool {
        self.active_emergencies.iter().any(|emergency| {
            emergency.ends > self.turn
                && emergency.is_a_war()
                && ((emergency.target == first && emergency.members.contains(&second))
                    || (emergency.target == second && emergency.members.contains(&first)))
        })
    }

    fn emergency_coalition_pair(&self, first: usize, second: usize) -> bool {
        self.active_emergencies.iter().any(|emergency| {
            emergency.ends > self.turn
                && emergency.is_a_war()
                && emergency.members.contains(&first)
                && emergency.members.contains(&second)
        })
    }

    /// The city an Emergency wants `member` to take from its target.
    pub(crate) fn emergency_objective(&self, member: usize) -> Option<&Emergency> {
        self.active_emergencies
            .iter()
            .filter(|emergency| {
                emergency.ends > self.turn
                    && emergency.is_a_war()
                    && emergency.members.contains(&member)
                    && self
                        .cities
                        .get(&emergency.city)
                        .is_some_and(|city| city.owner == emergency.target)
            })
            .min_by_key(|emergency| (emergency.ends, emergency.id))
    }

    /// Seat the oldest still-valid queued Emergency, if a Special Session is
    /// allowed to open at all. A queued proposal simply waits its turn rather
    /// than being dropped, because the crisis has not gone away.
    /// Open a Special Session on every request that was called and still
    /// stands. Of 3,198 in live games 449 heard more than one, up to seven.
    fn convene_pending_emergency(&mut self) {
        if self.congress.is_some()
            || self.last_special_session > 0
                && self.turn < self.last_special_session + SPECIAL_SESSION_SPACING
        {
            return;
        }
        let mut heard = Vec::new();
        for mut proposal in std::mem::take(&mut self.pending_emergencies) {
            proposal.eligible.retain(|player| {
                self.players
                    .get(*player)
                    .is_some_and(|candidate| candidate.alive && candidate.is_major())
            });
            let valid = !proposal.eligible.is_empty()
                && self
                    .players
                    .get(proposal.target)
                    .is_some_and(|target| target.alive && target.is_major())
                && self.emergency_still_stands(&proposal);
            if valid {
                heard.push(proposal);
            }
        }
        self.pending_emergencies = heard;
        let resolutions: Vec<CongressResolution> = self
            .pending_emergencies
            .iter()
            .filter(|proposal| proposal.called_by.is_some())
            .map(|proposal| CongressResolution {
                id: Self::emergency_resolution_id(proposal.id),
                title: emergencies::emergency_title(&proposal.kind).to_string(),
                choices: vec!["A:support".to_string(), "B:oppose".to_string()],
                ballots: BTreeMap::new(),
            })
            .collect();
        if resolutions.is_empty() {
            return;
        }
        self.last_special_session = self.turn;
        self.congress = Some(CongressSession {
            convened: self.turn,
            closes: self.congress_vote_deadline(),
            resolutions,
        });
    }

    fn request_city_capture_emergency(&mut self, target: usize, city: u32, defeated: usize) {
        if !self.emergencies_are_heard_against(target)
            || self
                .pending_emergencies
                .iter()
                .any(|proposal| proposal.city == city)
            || self
                .active_emergencies
                .iter()
                .any(|emergency| emergency.city == city)
        {
            return;
        }

        let city_state = self.players[defeated].is_city_state();
        if !city_state && !self.leads_a_victory(target) {
            return;
        }

        let eligible: BTreeSet<usize> = self
            .players
            .iter()
            .filter(|player| {
                player.id != target
                    && player.alive
                    && player.is_major()
                    && !self.are_friends(player.id, target)
                    && !self.are_allied(player.id, target)
            })
            .filter(|player| {
                if city_state {
                    player
                        .envoys
                        .iter()
                        .any(|(minor, count)| *minor == defeated && *count > 0)
                } else {
                    self.has_a_city_on_the_continent_of(player.id, city)
                }
            })
            .map(|player| player.id)
            .collect();
        if eligible.is_empty() {
            return;
        }

        let id = self.next_id;
        self.next_id += 1;
        self.pending_emergencies.push(EmergencyProposal {
            id,
            kind: if city_state { "city_state" } else { "military" }.to_string(),
            target,
            city,
            original_owner: self.cities[&city].original_owner,
            eligible,
            requested: self.turn,
            religion: None,
            called_by: None,
        });
        // A one-round ballot has to start before the first player acts.
        // Earlier players would miss a session opened during this capture, so
        // `process_congress` opens it.
    }

    fn record_emergency_presence(&mut self, member: usize) {
        let points: Vec<(u32, i64)> = self
            .active_emergencies
            .iter()
            .filter(|emergency| emergency.members.contains(&member))
            .map(|emergency| {
                let count = self
                    .units
                    .values()
                    .filter(|unit| {
                        let land = self.map.tiles[&unit.pos].owner_city;
                        let class = self.rules.units[unit.kind].class.as_str();
                        unit.owner == member
                            && if emergency.is_a_war() {
                                class == "military"
                                    && land
                                        .and_then(|city| self.cities.get(&city))
                                        .is_some_and(|city| city.owner == emergency.target)
                            } else {
                                class == "religious" && land == Some(emergency.city)
                            }
                    })
                    .count() as i64;
                (emergency.id, count)
            })
            .collect();
        for (id, points) in points {
            if points > 0 {
                let emergency = self
                    .active_emergencies
                    .iter_mut()
                    .find(|emergency| emergency.id == id)
                    .unwrap();
                *emergency.contributions.entry(member).or_insert(0) += points;
            }
        }
    }

    fn resolve_emergency(&mut self, id: u32, success: bool) {
        let Some(index) = self
            .active_emergencies
            .iter()
            .position(|emergency| emergency.id == id)
        else {
            return;
        };
        let emergency = self.active_emergencies.remove(index);
        self.lock_out_emergency(&emergency);
        if success {
            for member in emergency.members.iter().filter(|member| {
                emergency
                    .contributions
                    .get(member)
                    .is_some_and(|points| *points > 0)
            }) {
                self.players[*member].diplomatic_favor += self.emergency_favor(*member, 100.0);
                let reward = match emergency.kind.as_str() {
                    "city_state" => Some(("emergency_gold_per_envoy".to_string(), 1)),
                    "military" => Some((format!("emergency_heal_in:{}", emergency.target), 5)),
                    _ => None,
                };
                if let Some((key, amount)) = reward {
                    *self.players[*member].counters.entry(key).or_insert(0) += amount;
                }
                self.reward_emergency_member(&emergency, *member);
                self.add_historic_moment(*member, "MOMENT_EMERGENCY_WON_AS_MEMBER");
            }
        } else {
            self.players[emergency.target].diplomatic_favor += 200.0;
            self.add_historic_moment(emergency.target, "MOMENT_EMERGENCY_WON_AS_TARGET");
            if emergency.kind == "city_state" {
                *self.players[emergency.target]
                    .counters
                    .entry("emergency_city_state_route_gold".to_string())
                    .or_insert(0) += 2;
            } else if emergency.kind != "military" {
                self.reward_emergency_target(&emergency);
            } else {
                for member in emergency.members {
                    *self.players[emergency.target]
                        .counters
                        .entry(format!("emergency_city_strike_vs:{member}"))
                        .or_insert(0) += 2;
                }
            }
        }
    }

    fn process_emergencies(&mut self) {
        // No Congress, no Emergencies: a battlefield has nobody to convene.
        if self.is_arena() {
            return;
        }
        self.share_emergency_visibility();
        let mut settled = self.settle_religious_emergencies();
        settled.extend(self.active_emergencies.iter().filter_map(|emergency| {
            (self.turn >= emergency.ends || !self.cities.contains_key(&emergency.city))
                .then_some((emergency.id, false))
        }));
        // One already settled above is gone when its second entry comes up.
        for (id, success) in settled {
            self.resolve_emergency(id, success);
        }
    }

    // -------------------------------------------------- eras & tourism

    /// The `MOMENT_CITY_SIZE_*_FIRST` ladder: the first time any city of this
    /// civilization reaches 10, 15, 20 and 25 Population, +1 each, or +2 as the
    /// `_FIRST_IN_WORLD` variant. The four thresholds are the ones the shipped
    /// moment descriptions name.
    fn note_city_size_moment(&mut self, pid: usize, pop: i64) {
        if !self.players[pid].is_major() {
            return;
        }
        let Some(size) = [
            (10, "small"),
            (15, "medium"),
            (20, "large"),
            (25, "extra_large"),
        ]
        .into_iter()
        .find(|(threshold, _)| *threshold == pop)
        .map(|(_, name)| name) else {
            return;
        };
        let key = format!("city_size:{size}");
        let (ordinary, world_first) = match size {
            "small" => (
                "MOMENT_CITY_SIZE_SMALL_FIRST",
                "MOMENT_CITY_SIZE_SMALL_FIRST_IN_WORLD",
            ),
            "medium" => (
                "MOMENT_CITY_SIZE_MEDIUM_FIRST",
                "MOMENT_CITY_SIZE_MEDIUM_FIRST_IN_WORLD",
            ),
            "large" => (
                "MOMENT_CITY_SIZE_LARGE_FIRST",
                "MOMENT_CITY_SIZE_LARGE_FIRST_IN_WORLD",
            ),
            "extra_large" => (
                "MOMENT_CITY_SIZE_EXTRA_LARGE_FIRST",
                "MOMENT_CITY_SIZE_EXTRA_LARGE_FIRST_IN_WORLD",
            ),
            _ => unreachable!(),
        };
        self.first_historic_moment(pid, &key, Some(ordinary), Some(world_first));
    }

    /// All non-growth population grants come through this boundary so a hut
    /// or Angkor Wat cannot skip a city-size threshold.
    fn increase_city_population(&mut self, cid: u32, amount: i32) {
        if amount <= 0 || !self.cities.contains_key(&cid) {
            return;
        }
        let pid = self.cities[&cid].owner;
        for _ in 0..amount {
            let pop = {
                let city = self.cities.get_mut(&cid).unwrap();
                city.pop += 1;
                city.pop as i64
            };
            self.apply_growth_pressure(cid);
            self.note_city_size_moment(pid, pop);
        }
    }

    /// `MOMENT_GOVERNMENT_ENACTED_TIER_N_FIRST`, +2, or +3 as
    /// `_FIRST_IN_WORLD`. Tiers follow the shipped unlock civics: Political
    /// Philosophy opens tier 1, Divine Right / Exploration / Reformed Church
    /// tier 2, the Modern trio tier 3, and the Information trio tier 4.
    fn note_government_tier_moment(&mut self, pid: usize, government: &str) {
        if !self.players[pid].is_major() {
            return;
        }
        let tier = match government {
            "autocracy" | "oligarchy" | "classical_republic" => 1,
            "monarchy" | "merchant_republic" | "theocracy" => 2,
            "communism" | "democracy" | "fascism" => 3,
            "corporate_libertarianism" | "digital_democracy" | "synthetic_technocracy" => 4,
            // Chiefdom is the starting government and names no moment.
            _ => return,
        };
        let key = format!("government_tier:{tier}");
        let (ordinary, world_first) = match tier {
            1 => (
                "MOMENT_GOVERNMENT_ENACTED_TIER_1_FIRST",
                "MOMENT_GOVERNMENT_ENACTED_TIER_1_FIRST_IN_WORLD",
            ),
            2 => (
                "MOMENT_GOVERNMENT_ENACTED_TIER_2_FIRST",
                "MOMENT_GOVERNMENT_ENACTED_TIER_2_FIRST_IN_WORLD",
            ),
            3 => (
                "MOMENT_GOVERNMENT_ENACTED_TIER_3_FIRST",
                "MOMENT_GOVERNMENT_ENACTED_TIER_3_FIRST_IN_WORLD",
            ),
            4 => (
                "MOMENT_GOVERNMENT_ENACTED_TIER_4_FIRST",
                "MOMENT_GOVERNMENT_ENACTED_TIER_4_FIRST_IN_WORLD",
            ),
            _ => unreachable!(),
        };
        self.first_historic_moment(pid, &key, Some(ordinary), Some(world_first));
    }

    /// `MOMENT_TECH_RESEARCHED_IN_ERA_FIRST` (+1) and
    /// `MOMENT_CIVIC_CULTURVATED_IN_ERA_FIRST` (+1), each doubled to +2 by their
    /// `_IN_WORLD` variant: the first node a civilization finishes from each era
    /// of each tree, once per era per tree.
    ///
    /// These two are among the highest-frequency Historic Moments in the
    /// shipped game — every civilization earns up to eight of each over a full
    /// game — and CIVVIS awarded neither, which is a large part of why 79% of
    /// its age transitions were Dark.
    fn note_era_first_tree_node(&mut self, pid: usize, technology: bool, node: &str) {
        // Only a major banks Era Score, and only a major may hold the
        // first-in-world claim — otherwise a city-state researching ahead
        // silently downgrades every major's moment from +2 to +1.
        if !self.players[pid].is_major() {
            return;
        }
        let era = if technology {
            self.rules.techs.get(node).map(|spec| spec.era)
        } else {
            self.rules.civics.get(node).map(|spec| spec.era)
        };
        let Some(era) = era else {
            return;
        };
        let tree = if technology { "tech" } else { "civic" };
        let key = format!("era_first:{tree}:{era}");
        let (ordinary, world_first) = if technology {
            (
                "MOMENT_TECH_RESEARCHED_IN_ERA_FIRST",
                "MOMENT_TECH_RESEARCHED_IN_ERA_FIRST_IN_WORLD",
            )
        } else {
            (
                "MOMENT_CIVIC_CULTURVATED_IN_ERA_FIRST",
                "MOMENT_CIVIC_CULTURVATED_IN_ERA_FIRST_IN_WORLD",
            )
        };
        self.first_historic_moment(pid, &key, Some(ordinary), Some(world_first));
    }

    /// Which Normal-Age Dedication triggers a finished building pays out.
    /// Civ VI names three building shapes, and the first two are named the
    /// same way as each other: PER_CULTURE_BUILDING_CONSTRUCTED and
    /// PER_SCIENCE_BUILDING_CONSTRUCTED, which is a building that yields that
    /// yield. The third is any building of the Industrial era or later.
    fn note_dedicated_building(&mut self, pid: usize, building: &str, spec: &BuildingSpec) {
        if spec.wonder {
            return;
        }
        if spec.yields.culture > 0.0 {
            self.dedication_trigger(pid, "culture_building", 1);
        }
        if spec.yields.science > 0.0 {
            self.dedication_trigger(pid, "science_building", 1);
        }
        let era = spec
            .tech
            .as_deref()
            .and_then(|tech| self.rules.techs.get(tech))
            .map(|tech| tech.era)
            .or_else(|| {
                spec.civic
                    .as_deref()
                    .and_then(|civic| self.rules.civics.get(civic))
                    .map(|civic| civic.era)
            })
            .unwrap_or(0);
        if era >= INDUSTRIAL_ERA {
            self.dedication_trigger(pid, "industrial_building", 1);
        }
        // Sky and Stars: "+1 Era Score for each Aerodrome building
        // constructed". The Aerodrome itself is no building.
        if spec
            .district
            .is_some_and(|district| self.district_is_family(district, crate::name!("aerodrome")))
        {
            self.dedication_trigger(pid, "aerodrome_building", 1);
        }
        let _ = building;
    }

    /// Date a new warning can announce. Both Eras_XP1 bounds scale as costs do,
    /// and the warning counts 9 through 0 for the full ten turns at any speed:
    /// measured on the Online host, and the game's library reads them the same
    /// way for every speed. The first playable turn is 1 even though a fresh
    /// world stores 0 in world_era_since.
    fn era_warning_end(&self) -> Option<u32> {
        let start = self.world_era_since.max(1);
        let earliest = start.saturating_add(self.game_speed.scale_whole(ERA_MINIMUM_TURNS));
        let latest = start.saturating_add(self.game_speed.scale_whole(ERA_MAXIMUM_TURNS));
        let end = self.turn.saturating_add(NEXT_ERA_COUNTDOWN_TURNS);
        if end >= latest {
            return Some(latest);
        }
        if end < earliest {
            return None;
        }
        (self.era_from_progress() > self.world_era).then_some(end)
    }

    /// On a world-era transition, each civilization receives dynamic Normal
    /// and Golden thresholds based on era and empire size. Climbing directly
    /// from a Dark Age to the Golden threshold produces a Heroic Age and
    /// three simultaneous dedication choices.
    pub(crate) fn process_eras(&mut self) {
        if self.world_era + 1 >= ERA_NAMES.len() {
            return;
        }
        // Preserve a running warning, including a countdown supplied by
        // the host. Only a world still waiting for a warning needs a poll.
        if self.world_era_countdown_end.is_none() {
            self.world_era_countdown_end = self.era_warning_end();
        }
        let Some(end) = self.world_era_countdown_end else {
            return;
        };
        if self.turn < end {
            return;
        }
        let previous_world_era = self.world_era;
        let era = self.world_era + 1;
        self.world_era = era;
        self.extend_trade_routes_for_era(previous_world_era);
        self.world_era_since = self.turn;
        self.world_era_countdown_end = None;
        let majors: Vec<usize> = self
            .players
            .iter()
            .filter(|player| !player.is_minor && !player.is_barbarian)
            .map(|player| player.id)
            .collect();
        let era_name = ERA_NAMES.get(era).copied().unwrap_or("a new");
        for pid in majors.clone() {
            self.note(pid, "General", format!("entered the {era_name} era"), None);
        }
        // Above Prince every AI civilization enters the new era holding a
        // handful of free Eurekas and Inspirations: its own rung's count, the
        // game's unless the seat was dealt a cheat level of its own.
        for pid in majors.clone() {
            let era_boosts = self
                .ai_handicap_spec(pid)
                .map_or(0, |spec| spec.ai_era_boosts);
            if era_boosts > 0 {
                self.grant_random_boosts(pid, era_boosts, true);
                self.grant_random_boosts(pid, era_boosts, false);
            }
        }
        let speed = self.game_speed;
        for pid in majors.iter().copied() {
            let cities = self.player_city_ids(pid).len().max(1) as i64;
            let gift = seat_gift()
                .filter(|_| self.is_handicap_exempt(pid))
                .map_or(0, |gift| gift.era_score);
            let player = &mut self.players[pid];
            player.era_score += gift;
            let (normal, golden) = Self::age_thresholds(
                speed,
                previous_world_era,
                cities,
                player.past_dark_ages,
                player.past_golden_ages,
            );
            // 0 is a save from before thresholds were kept. Three past Dark
            // Ages can ask for less than nothing, and that stands.
            let normal = if player.normal_age_threshold != 0 {
                player.normal_age_threshold
            } else {
                normal
            };
            let golden = if player.golden_age_threshold > normal {
                player.golden_age_threshold
            } else {
                golden
            };
            let previous = player.age.clone();
            player.age = if player.era_score >= golden && previous == "dark" {
                "heroic".to_string()
            } else if player.era_score >= golden {
                "golden".to_string()
            } else if player.era_score < normal {
                "dark".to_string()
            } else {
                "normal".to_string()
            };
            player.dedications.clear();
            player.dedication_choices = if player.age == "heroic" { 3 } else { 1 };
            player.era_score = 0;
            player.era_score_baseline = 0;
            // The era that just ended becomes the evidence for the dedication
            // about to be chosen, and the new one starts its own tally.
            player.last_era_triggers = std::mem::take(&mut player.era_triggers);
            // The age just entered counts toward the next threshold: shipped
            // THRESHOLD_SHIFT_PER_PAST_DARK_AGE -5 and
            // _PER_PAST_GOLDEN_AGE +5 make ages self-correcting, so a
            // civilization that has struggled finds Normal easier to reach
            // next time and one that has prospered finds it harder. Heroic
            // counts as the Golden Age it is.
            match player.age.as_str() {
                "dark" => player.past_dark_ages += 1,
                "golden" | "heroic" => player.past_golden_ages += 1,
                _ => {}
            }
            (player.normal_age_threshold, player.golden_age_threshold) = Self::age_thresholds(
                speed,
                era,
                cities,
                player.past_dark_ages,
                player.past_golden_ages,
            );
        }
        // A Dark Age card is a loan against the age that offered it. Climbing
        // out of the Dark Age — or simply leaving the eras that card belongs
        // to — takes it back out of its Wildcard slot.
        let era = self.world_era;
        for pid in 0..self.players.len() {
            let age = self.players[pid].age.clone();
            let expired: Vec<Name> = self.players[pid]
                .policies
                .iter()
                .filter(|policy| {
                    self.rules
                        .policies
                        .get(policy.as_str())
                        .is_some_and(|spec| !spec.offered(&age, era))
                })
                .cloned()
                .collect();
            for policy in expired {
                self.players[pid]
                    .policies
                    .retain(|slotted| *slotted != policy);
            }
        }
    }

    /// Which worlds this civilization has found, as indices into
    /// [`EXOPLANET_TARGETS`].
    ///
    /// The neighbourhood is the same for everybody — it is a fact about the
    /// sky, not about a civilization — so the *order* worlds are found in is
    /// one shuffle drawn from the game's own seed and shared by every player.
    /// What differs is how far down that order each of them has got, which is
    /// what their instruments above the air have bought them.
    pub fn exoplanet_survey(&self, pid: usize) -> Vec<usize> {
        let depth = EXOPLANET_SURVEY
            .iter()
            .filter(|(project, _)| self.players[pid].science_projects.contains(*project))
            .map(|(_, found)| *found)
            .sum::<usize>()
            + self.exoplanet_laser_stations(pid);
        if depth == 0 {
            return Vec::new();
        }
        let mut order: Vec<usize> = (0..EXOPLANET_TARGETS.len()).collect();
        // A Fisher-Yates shuffle off the map seed, so a given world is found in
        // a given order every time that world is played and in a different one
        // in the next. Drawn with the same splitmix the rest of the engine
        // uses rather than the live RNG, because reading the live stream here
        // would make every later roll in the game depend on how many space
        // projects happen to have finished.
        let mut state = self.seed ^ 0x9E37_79B9_7F4A_7C15;
        for index in (1..order.len()).rev() {
            state = state
                .wrapping_add(0x9E37_79B9_7F4A_7C15)
                .rotate_left(31)
                .wrapping_mul(0xBF58_476D_1CE4_E5B9);
            let pick = (state >> 33) as usize % (index + 1);
            order.swap(index, pick);
        }
        order.truncate(depth.min(EXOPLANET_TARGETS.len()));
        order
    }

    fn exoplanet_laser_stations(&self, pid: usize) -> usize {
        let counters = &self.players[pid].counters;
        (counters
            .get("project:lagrange_laser_station")
            .copied()
            .unwrap_or(0)
            + counters
                .get("project:terrestrial_laser_station")
                .copied()
                .unwrap_or(0))
        .max(0) as usize
    }

    /// The world the expedition sets out for, decided the moment it launches.
    ///
    /// The best world found, and the nearest of those if two are graded alike.
    /// It aims for the *best* rather than the nearest because a light-year
    /// currently costs nothing — see [`Game::exoplanet_destination`], which is the
    /// whole trip whichever world it is — so there is nothing to trade a worse
    /// world for. A civilization that surveyed nothing takes the one anybody
    /// would already have heard of.
    pub fn exoplanet_choice(&self, pid: usize) -> &'static str {
        self.exoplanet_survey(pid)
            .into_iter()
            .map(|index| &EXOPLANET_TARGETS[index])
            .max_by(|a, b| {
                a.grade
                    .cmp(&b.grade)
                    .then(b.light_years.total_cmp(&a.light_years))
            })
            .map(|target| target.id)
            .unwrap_or(EXOPLANET_DEFAULT_TARGET)
    }

    /// The world the expedition is going to, or would go to if it left now.
    pub fn exoplanet_target(&self, pid: usize) -> &'static ExoplanetTarget {
        let chosen = self.players[pid]
            .exoplanet_target
            .as_deref()
            .unwrap_or_else(|| self.exoplanet_choice(pid));
        EXOPLANET_TARGETS
            .iter()
            .find(|target| target.id == chosen)
            // A save naming a world this build does not have is a save from a
            // future roster, not a corrupt one. Fall back rather than panic.
            .unwrap_or_else(|| {
                EXOPLANET_TARGETS
                    .iter()
                    .find(|target| target.id == EXOPLANET_DEFAULT_TARGET)
                    .expect("the default target is in the roster")
            })
    }

    /// Native flight speed for the interval starting on this turn. Speculative
    /// play uses the model even if the host supplied a speed for the rankings.
    ///
    /// A Lagrange station adds its light year wherever it was built. A
    /// Terrestrial station adds its light year only while its own city is
    /// fully powered, and it adds `TERRESTRIAL_LASER_POWER` to that city's
    /// demand. Live Deity: in civvis-t11-20261208T163606Z-cont1 three pad
    /// cities with too little Power (Addis Ababa 8 free of 24 required)
    /// completed seven Terrestrial stations from t169 to t177 and World
    /// Rankings read 1 light year a turn throughout. The race was lost at
    /// 23 of 25. In the ten Deity Science wins read alongside it, every pad
    /// was fully powered and each completion raised the speed by one.
    fn modeled_exoplanet_speed(&self, pid: usize, interval_start: u32) -> f64 {
        let p = &self.players[pid];
        if !p.science_projects.contains("exoplanet_expedition") {
            return 0.0;
        }
        1.0 + p
            .counters
            .get("project:lagrange_laser_station")
            .copied()
            .unwrap_or(0) as f64
            + self.powered_terrestrial_laser_stations(pid) as f64
            + self.station_flight_bonus(pid, interval_start)
    }

    /// Terrestrial Laser Stations standing in `pid`'s cities that are fully
    /// powered now.
    fn powered_terrestrial_laser_stations(&self, pid: usize) -> i64 {
        if self.players[pid]
            .counters
            .get("project:terrestrial_laser_station")
            .is_none_or(|built| *built <= 0)
        {
            return 0;
        }
        self.cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| (city, self.terrestrial_laser_stations_in(city)))
            .filter(|(city, stations)| *stations > 0 && self.city_is_powered_uncached(city))
            .map(|(_, stations)| stations)
            .sum()
    }

    fn advance_exoplanet(&mut self, pid: usize) {
        if !self.victory_eligible(pid)
            || !self.players[pid]
                .science_projects
                .contains("exoplanet_expedition")
        {
            return;
        }
        let destination = self.science_victory_points_needed(pid);
        // Congress has settled this turn's competitions already. A prize
        // just announced affects the flight ahead, after this elapsed leg.
        let speed = self.modeled_exoplanet_speed(pid, self.turn.saturating_sub(1));
        self.players[pid].exoplanet_distance =
            (self.players[pid].exoplanet_distance + speed).min(destination);
        if self.players[pid].exoplanet_distance >= destination {
            self.set_winner(pid, "science");
        }
    }

    /// Reconstruct pressure for an older save that predates the per-rival
    /// ledger. The value is frozen into `tourism_pressure` the next time this
    /// source generates Tourism against the target.
    fn legacy_tourism_pressure(&self, source: usize, target: usize) -> f64 {
        let player = &self.players[source];
        let religious = player
            .religious_tourism_lifetime
            .clamp(0.0, player.tourism_lifetime.max(0.0));
        let targeted_total = player.targeted_tourism.values().copied().sum::<f64>();
        let secular = (player.tourism_lifetime - religious - targeted_total).max(0.0);
        let targeted = player.targeted_tourism.get(&target).copied().unwrap_or(0.0);
        (secular + targeted) * self.international_tourism_multiplier(source, target, false)
            + religious * self.international_tourism_multiplier(source, target, true)
    }

    fn add_passive_tourism(
        &mut self,
        pid: usize,
        tourism: f64,
        religious: f64,
        film_studio_tourism: f64,
        film_studio_religious: f64,
    ) {
        // A per-turn total is a sum of percentage-scaled sources and can come
        // out a hair below zero (-7e-5 on a mirrored board), and `clamp`
        // panics whenever its upper bound is below its lower one.
        let tourism = tourism.max(0.0);
        let religious = religious.clamp(0.0, tourism);
        let pressure: Vec<(usize, f64)> = self
            .players
            .iter()
            .filter(|target| {
                target.id != pid
                    && !self.same_team(pid, target.id)
                    && target.alive
                    && target.is_major()
                    && self.has_met(pid, target.id)
            })
            .map(|target| {
                let modern_target = self.player_era(target.id) >= 5;
                let target_tourism = tourism
                    + if modern_target {
                        film_studio_tourism
                    } else {
                        0.0
                    };
                let target_religious = (religious
                    + if modern_target {
                        film_studio_religious
                    } else {
                        0.0
                    })
                .clamp(0.0, target_tourism.max(0.0));
                let target_secular = (target_tourism - target_religious).max(0.0);
                let added = target_secular
                    * self.international_tourism_multiplier(pid, target.id, false)
                    + target_religious
                        * self.international_tourism_multiplier(pid, target.id, true);
                (
                    target.id,
                    self.tourism_pressure_against(pid, target.id) + added,
                )
            })
            .collect();
        let player = &mut self.players[pid];
        player.tourism_lifetime += tourism;
        player.religious_tourism_lifetime += religious;
        for (target, total) in pressure {
            player.tourism_pressure.insert(target, total);
        }
    }

    fn do_end_turn(&mut self) {
        if self.planning_role == PlanningRole::Seat {
            // A seat's private planning world is discarded the moment its
            // plan is harvested, and the harvest reads only the actions
            // logged before this close. All that must still happen is the
            // cursor movement the planning agent's own turn loop observes.
            let n = self.players.len();
            for i in 1..=n {
                let cand = (self.current + i) % n;
                if self.players[cand].alive {
                    if cand != self.current {
                        let wrapped = cand <= self.current;
                        self.current = cand;
                        if wrapped {
                            self.turn += 1;
                        }
                    }
                    return;
                }
            }
            return;
        }
        self.retire_the_cityless();
        if self.is_finished() {
            return;
        }
        // Strength is part of the live war ledger, not just its opening and
        // closing snapshots. Refresh after every civilization has completed
        // its actions so the next observation sees the latest total and peak.
        self.sync_war_log();
        self.recall_routes_to_enemies();
        let ending = self.current;
        let n = self.players.len();
        let mut nxt = None;
        for i in 1..=n {
            let cand = (self.current + i) % n;
            if self.players[cand].alive {
                nxt = Some(cand);
                break;
            }
        }
        let nxt = match nxt {
            Some(x) if x != self.current => x,
            _ => return,
        };
        let wrapped = nxt <= self.current;
        // This is a player-turn boundary, not a world-turn boundary. Ground
        // that fell out of sight while `ending` was acting now becomes normal
        // remembered terrain; `nxt` starts with a fresh union that the
        // post-action visibility refresh will seed from its current sight.
        self.players[ending].turn_visible.clear();
        self.players[ending].turn_units.clear();
        self.players[nxt].turn_visible.clear();
        self.players[nxt].turn_units.clear();
        self.current = nxt;
        if wrapped {
            if self.planning_role == PlanningRole::Rolling {
                // The prepare walk's loop condition is `turn == cycle_turn`:
                // wrapping out of the cycle is the walk's exit, and the
                // rolling world is discarded on it. The world systems, the
                // next turn's upkeep, and the score check below would be
                // computed for a world nothing will ever read again.
                self.turn += 1;
                return;
            }
            self.turn += 1;
            self.follow_live_yields();
            self.process_deforestation();
            self.process_climate();
            self.process_disasters();
            self.process_meteors();
            self.process_black_swans();
            self.barbarian_phase();
            self.process_eras();
            self.process_agendas();
            self.process_emergencies();
            self.process_congress();
            // A second refresh catches world-turn systems such as Emergencies
            // and city-state suzerainty changes that run between player turns.
            self.sync_war_log();
            self.check_culture_victory();
            // A Civ world's clock awards its score tiebreak. A Tactics clock
            // is deliberately different: if both sides are still alive at
            // the selected deadline, neither side won the battle.
            if self.turn_limit().is_some_and(|limit| self.turn > limit) && !self.is_finished() {
                if self.is_arena() {
                    self.declare_draw();
                } else {
                    // Ties resolve through the shipped chain (civics, cities,
                    // districts, Population, Great People, religion,
                    // technologies, wonders) before falling back to seat order.
                    let mut best: Option<((i64, [i64; 9]), i64)> = None;
                    let mut best_pid = 0;
                    let mut seen_teams = BTreeSet::new();
                    for pl in &self.players {
                        if pl.alive && pl.is_major() {
                            if pl.team.is_some_and(|team| !seen_teams.insert(team)) {
                                continue;
                            }
                            let representative = self
                                .team_members(pl.id)
                                .into_iter()
                                .filter(|member| self.players[*member].alive)
                                .min()
                                .unwrap_or(pl.id);
                            let key = (
                                self.team_score_rank_key(representative),
                                -(representative as i64),
                            );
                            if best.is_none() || key > best.unwrap() {
                                best = Some(key);
                                best_pid = representative;
                            }
                        }
                    }
                    if best.is_none() {
                        for pl in &self.players {
                            let key = (self.score_rank_key(pl.id), -(pl.id as i64));
                            if best.is_none() || key > best.unwrap() {
                                best = Some(key);
                                best_pid = pl.id;
                            }
                        }
                    }
                    // The count is taken on the wrap out of the final turn;
                    // `reported_turn` dates the result on the turn the limit
                    // names rather than on that wrap.
                    self.set_winner(best_pid, "score");
                    // Require-N at the limit: the banked score type may not have
                    // completed anybody's set, but the clock still ends the
                    // world. The seat holding the most banked types wins — the
                    // cap scorer breaks ties, having just banked score through
                    // the shipped chain — and the award keeps the turn limit's
                    // own victory type.
                    if !self.is_finished() && self.effective_required_victories() > 1 {
                        let most_banked = self
                            .players
                            .iter()
                            .filter(|pl| pl.alive && pl.is_major())
                            .max_by_key(|pl| {
                                (
                                    self.victories_won.get(&pl.id).map_or(0, BTreeSet::len),
                                    pl.id == best_pid,
                                    std::cmp::Reverse(pl.id),
                                )
                            })
                            .map(|pl| pl.id);
                        if let Some(leader) = most_banked {
                            self.crown(leader, "score");
                        }
                    }
                }
            }
            // The Mercy Rule: end the game the moment the board is beyond
            // reasonable doubt. The threshold came from the setup screen; the
            // model is the calibrated live win share the spectator ribbon
            // shows, on flat priors and soft-float transcendentals so every
            // platform crosses on the same turn (docs/ADJUDICATION.md holds
            // the measured agreement ladder). Checked after the real victory
            // sweeps and the turn-limit award, inside the same wrap, so mercy
            // can never outrank a victory the rules just recognised.
            if !self.is_finished() {
                if let Some(threshold) = self.mercy_rule {
                    if let Some(leader) = crate::odds::mercy_leader(self, threshold) {
                        // The lanes go on before the crown, not after it: the
                        // verdict note and the finish screen read the
                        // composed label, and the board
                        // they are describing is the one standing at this
                        // crossing. Cleared again if the crown is refused —
                        // a play-on extension can decline this very result —
                        // so no unrelated later ending inherits them.
                        self.mercy_lanes = self.leading_victory_lanes(leader);
                        if !self.set_winner(leader, MERCY_VICTORY) {
                            self.mercy_lanes.clear();
                        }
                    }
                }
            }
        }
        if !self.is_finished() {
            self.begin_turn(self.current);
            // Production, healing, levies, policy effects, and governors can
            // alter a live total at the beginning of the next seat's turn.
            self.sync_war_log();
            self.recall_routes_to_enemies();
        }
    }

    // ------------------------------------------------------- turn engine

    /// One owned, unpillaged tile per city satisfying the predicate.
    fn owned_tiles_where(&self, pid: usize, want: impl Fn(&crate::world::Tile) -> bool) -> i64 {
        self.cities
            .values()
            .filter(|c| c.owner == pid)
            .flat_map(|c| c.owned_tiles.iter())
            .filter(|pos| {
                self.map
                    .get(**pos)
                    .is_some_and(|tile| !tile.pillaged && want(tile))
            })
            .count() as i64
    }

    fn record_kill(&mut self, pid: usize, weapon: Option<&str>, victim: &Unit) {
        self.tally_combat_removal(pid, victim.owner, victim.kind);
        if !self.visibility_suppressed {
            bump(&mut self.players[pid], "kills");
            if let Some(kind) = weapon {
                let mut key = String::with_capacity("kill_with:".len() + kind.len());
                key.push_str("kill_with:");
                key.push_str(kind);
                if let Some(v) = self.players[pid].counters.get_mut(&key) {
                    *v += 1;
                } else {
                    self.players[pid].counters.insert(key, 1);
                }
            }
            {
                let vkind = victim.kind.as_str();
                let mut key = String::with_capacity("kill_kind:".len() + vkind.len());
                key.push_str("kill_kind:");
                key.push_str(vkind);
                if let Some(v) = self.players[pid].counters.get_mut(&key) {
                    *v += 1;
                } else {
                    self.players[pid].counters.insert(key, 1);
                }
            }
            // The loss side of the same ledger. Only `kills` and `barbs_killed`
            // existed, so a game could say what an empire took from the
            // barbarians but never what the barbarians took from it. Free Cities
            // also carry `is_barbarian`; a revolt's garrison is not a raider, so
            // it is excluded here.
            if self.players[pid].is_barbarian && !self.players[pid].is_free_city {
                bump(&mut self.players[victim.owner], "lost_to_barbarians");
            }
        } else if self.players[pid].is_major() {
            // Speculative search branches (`visibility_suppressed == true`) skip
            // pure telemetry counters so hypothetical kills do not trigger
            // copy-on-write `Arc<Player>` / `Arc<BTreeMap>` clones; only keep
            // the kill triggers that can unlock a pending boost.
            if let Some(kind) = weapon {
                let pending = match kind {
                    "slinger" => {
                        let t = crate::name!("archery");
                        !self.players[pid].techs.contains(&t)
                            && !self.players[pid].boosted_techs.contains(&t)
                    }
                    "spearman" => {
                        let t = crate::name!("military_tactics");
                        !self.players[pid].techs.contains(&t)
                            && !self.players[pid].boosted_techs.contains(&t)
                    }
                    "musketman" => {
                        let t = crate::name!("square_rigging");
                        !self.players[pid].techs.contains(&t)
                            && !self.players[pid].boosted_techs.contains(&t)
                    }
                    "knight" => {
                        let t = crate::name!("military_science");
                        !self.players[pid].techs.contains(&t)
                            && !self.players[pid].boosted_techs.contains(&t)
                    }
                    "quadrireme" => {
                        let c = crate::name!("naval_tradition");
                        !self.players[pid].civics.contains(&c)
                            && !self.players[pid].boosted_civics.contains(&c)
                    }
                    _ => false,
                };
                if pending {
                    bump(&mut self.players[pid], &format!("kill_with:{kind}"));
                }
            }
            if victim.kind == crate::name!("fighter") {
                let t = crate::name!("guidance_systems");
                if !self.players[pid].techs.contains(&t)
                    && !self.players[pid].boosted_techs.contains(&t)
                {
                    bump(&mut self.players[pid], "kill_kind:fighter");
                }
            }
        }
        if self.players[victim.owner].is_barbarian {
            let need_barbs = !self.visibility_suppressed || {
                let t = crate::name!("bronze_working");
                self.players[pid].is_major()
                    && !self.players[pid].techs.contains(&t)
                    && !self.players[pid].boosted_techs.contains(&t)
            };
            if need_barbs {
                bump(&mut self.players[pid], "barbs_killed");
            }
        } else {
            // Every Dedication that pays for kills excludes Barbarians.
            if self.rules.units[victim.kind].domain.as_deref() == Some("sea") {
                self.dedication_trigger(pid, "naval_kill", 1);
            }
            match victim.formation {
                1 => self.dedication_trigger(pid, "corps_kill", 1),
                2 => self.dedication_trigger(pid, "army_kill", 1),
                _ => {}
            }
            if weapon == Some("giant_death_robot") {
                self.dedication_trigger(pid, "robot_kill", 1);
            }
        }
        if !self.players[victim.owner].is_barbarian
            && self.grants_city_state_unique_bonus(pid, "Wolin")
        {
            let point_kind = weapon.and_then(|kind| {
                self.rules
                    .units
                    .get(kind)
                    .and_then(|spec| wolin_great_person_class(kind, spec))
            });
            if let Some(point_kind) = point_kind {
                *self.players[pid]
                    .gpp
                    .entry(point_kind.to_string())
                    .or_insert(0.0) += self
                    .game_speed
                    .scale(self.rules.units[victim.kind].strength * 0.25);
            }
        }
        if !self.players[victim.owner].is_barbarian && self.has_ability(pid, "taxis") {
            if let Some(religion) = self.players[pid].religion.clone() {
                let pressure = self.civ_effect(pid, crate::name!("unit_kill_religious_pressure"));
                let targets: Vec<u32> = self
                    .cities
                    .values()
                    .filter(|city| self.wdist(city.pos, victim.pos) <= 10)
                    .map(|city| city.id)
                    .collect();
                for city_id in targets {
                    if !self.city_ignores_foreign_religion(&self.cities[&city_id], &religion) {
                        *self
                            .cities
                            .get_mut(&city_id)
                            .unwrap()
                            .pressure
                            .entry(religion.clone())
                            .or_insert(0.0) += pressure;
                    }
                }
                self.check_religious_victory();
            }
        }
        self.record_war_unit_loss(
            pid,
            victim.owner,
            &victim.kind,
            victim.formation,
            victim.pos,
        );
    }
}

#[cfg(test)]
mod chronicle_tests;
#[cfg(test)]
mod production_catalog_tests;

#[cfg(test)]
mod kept_yields_moves_tests;
#[cfg(test)]
mod produce_reach_tests;
#[cfg(test)]
mod refused_deck_tests;
#[cfg(test)]
mod route_wonder_tests;
#[cfg(test)]
mod yield_carry_tests;

#[cfg(test)]
mod dedication_era_tests;

#[cfg(test)]
mod team_tests;

#[cfg(test)]
mod border_growth_tests;

#[cfg(test)]
mod visibility_tests;

#[cfg(test)]
mod combat_scenarios;

#[cfg(test)]
mod combat_row_rules_tests;

#[cfg(test)]
mod gdr_armor_tests;

#[cfg(test)]
mod approach_arrival_tests;

#[cfg(test)]
mod movement_rule_tests;
#[cfg(test)]
mod movement_zoc_memo_tests;

#[cfg(test)]
mod victory_conditions;

#[cfg(test)]
mod counters_tests;
#[cfg(test)]
mod great_work_tests;
#[cfg(test)]
mod player_aside_tests;
#[cfg(test)]
mod world_boundary_tests;

#[cfg(test)]
mod government_deck;

#[cfg(test)]
mod district_mechanics;
mod rival_luxury_sales;
mod rival_yield_curve;
pub use rival_yield_curve::RivalYieldCurve;

#[cfg(test)]
mod diplomatic_relations_tests;
#[cfg(test)]
mod favor_income_tests;

#[cfg(test)]
mod world_lap_tests;

#[cfg(test)]
mod purchase_gate_tests;

#[cfg(test)]
mod purchase_price_memo_tests;

#[cfg(test)]
mod unit_upgrade_price_tests;

#[cfg(test)]
mod host_resource_price_tests;

#[cfg(test)]
mod host_upgrade_resource_tests;

#[cfg(test)]
mod regional_building_tests;

#[cfg(test)]
mod wonder_effect_cache_tests;

#[cfg(test)]
mod building_activity_cache_tests;

#[cfg(test)]
mod attack_reach_flood_tests;

#[cfg(test)]
mod luxury_allocation_tests;

#[cfg(test)]
mod fogged_elimination_tests;

#[cfg(test)]
mod host_war_permission_tests;

#[cfg(test)]
mod siege_support_eligibility_tests;

#[cfg(test)]
mod speed_rules_tests;

#[cfg(test)]
mod air_pillage_eligibility_tests;

#[cfg(test)]
mod native_great_person_recruitment_tests;

#[cfg(test)]
mod gran_colombia_traits_tests;

#[cfg(test)]
mod mongolia_combat_tests;

#[cfg(test)]
mod ranged_handicap_tests;

#[cfg(test)]
mod seat_cheat_level_tests;

#[cfg(test)]
mod rule_counters_hot_mask_tests {
    use super::*;

    #[test]
    fn rule_counters_hot_mask_and_range_walk_match_materialized() {
        let mut base = Counters::default();
        assert!(!base.has_yield_rules());
        assert!(!base.has_gp_building_yield_rules());
        assert!(!base.has_great_work_rules());
        assert!(!base.has_trading_post_rules());
        base.insert("kills".into(), 9);
        assert!(!base.has_yield_rules());

        base.insert("trading_post_city:10".into(), 1);
        base.insert("trading_post_city:30".into(), 1);
        base.insert("great_work:writing".into(), 2);
        assert!(base.has_yield_rules());
        assert!(base.has_trading_post_rules());
        assert!(base.has_great_work_rules());
        assert!(!base.has_gp_building_yield_rules());

        let mut fork = base.clone();
        fork.insert("trading_post_city:20".into(), 1);
        fork.remove("trading_post_city:30");
        *fork.entry("great_work:art".into()).or_insert(0) += 1;
        fork.insert("great_person:library_science".into(), 2);
        assert!(fork.has_gp_building_yield_rules());
        assert_eq!(fork.get("great_person:library_science"), Some(&2));
        assert_eq!(fork.get("great_person:university_science"), None);

        let mut tp = Vec::new();
        fork.for_each_rule_in_range("trading_post_city:", "trading_post_city;", |k, v| {
            tp.push((k.to_string(), v));
        });
        assert_eq!(
            tp,
            vec![
                ("trading_post_city:10".to_string(), 1),
                ("trading_post_city:20".to_string(), 1),
            ]
        );

        let mut gw = Vec::new();
        fork.for_each_rule_in_range("great_work:", "great_work;", |k, v| {
            gw.push((k.to_string(), v));
        });
        assert_eq!(
            gw,
            vec![
                ("great_work:art".to_string(), 1),
                ("great_work:writing".to_string(), 2),
            ]
        );

        let roundtrip: Counters =
            serde_json::from_str(&serde_json::to_string(&fork).unwrap()).unwrap();
        assert_eq!(roundtrip, fork);
        assert!(roundtrip.has_yield_rules());
        assert!(roundtrip.has_gp_building_yield_rules());
        assert!(roundtrip.has_great_work_rules());
        assert!(roundtrip.has_trading_post_rules());
        assert_eq!(roundtrip.get("great_person:library_science"), Some(&2));
    }
}

#[cfg(test)]
mod ruined_wonder_tests;
