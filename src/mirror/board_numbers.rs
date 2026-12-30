//! Our own figure for the numbers the game reports about our seat.
//!
//! The live board plans on what the game says: its prices, its menus, its
//! Housing. That hides a rule of ours that is wrong, because the wrong figure is
//! never read. Here those answers are taken away again, on a copy of the board,
//! and the engine works each number out from the same cities, cards and units.
//! `live_divergence` scores the two against each other, with no turn played in
//! between, so what differs is a rule or a reading.

use super::{LiveMirror, StateSnapshot};
use crate::game::{Game, Item};
use crate::name::Name;
use std::collections::BTreeSet;
use std::sync::Arc;

/// One number on one turn, as the game reports it and as our rules have it.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardNumber {
    pub name: &'static str,
    pub key: String,
    pub live: f64,
    pub ours: f64,
}

/// The board without the game's own answers. What a rule reads as its input
/// stays: the plots worked, Appeal, fresh water, Power, the routes' yields, the
/// Luxuries held.
pub(super) fn without_answers(game: &Game) -> Game {
    let mut game = game.clone();
    let host: &mut crate::game::HostMirror = &mut game;
    host.host_buildable = Default::default();
    host.host_purchasable = Default::default();
    host.host_plot_purchases = Default::default();
    host.host_district_capacity = Default::default();
    host.host_district_plots = Default::default();
    host.host_district_sites = Default::default();
    host.host_wonder_sites = Default::default();
    host.blocked_wonders = Default::default();
    host.blocked_districts = Default::default();
    host.host_unit_resource_prices = Default::default();
    host.host_laser_power_shortfalls = Default::default();
    host.host_maintenance = Default::default();
    host.observed_trade_capacity = Default::default();
    host.observed_spy_capacity = None;
    host.observed_score = Default::default();
    host.observed_military_power = Default::default();
    host.observed_city_amenity_adjustments = Default::default();
    host.observed_city_housing_adjustments = Default::default();
    host.observed_city_loyalty_per_turn = Default::default();
    host.observed_city_strength = Default::default();
    host.observed_city_ranged_strength = Default::default();
    for facts in Arc::make_mut(&mut host.host_unit_facts).values_mut() {
        facts.upgrade = None;
        facts.maintenance = None;
    }
    game
}

/// The item a menu key names. A district's price is the same on every site, so
/// the City Center stands in for one. A unit whose price rises with every copy
/// is left out: a board does not know how many its seat has trained.
fn item_of(game: &Game, key: &str, center: crate::Pos) -> Option<Item> {
    let (kind, name) = key.split_once(':')?;
    let by_copies = |unit: &str| {
        let spec = game.rules.units.get(unit);
        spec.is_none_or(|spec| spec.cost_per_copy > 0.0)
    };
    Some(match kind {
        "unit" if !by_copies(name) => Item::Unit {
            unit: Name::new(name),
        },
        "building" => Item::Building {
            building: Name::new(name),
        },
        "district" => Item::District {
            district: Name::new(name),
            pos: center,
        },
        "wonder" => Item::Wonder {
            wonder: Name::new(name),
            pos: center,
        },
        "project" => Item::Project {
            project: Name::new(name),
        },
        _ => return None,
    })
}

/// What each number is, for the report: its name, its unit and what it reads.
pub const BOARD_NUMBERS: &[(&str, &str, &str)] = &[
    ("board_housing", "housing", "per-city Housing"),
    (
        "board_amenities",
        "amenities",
        "per-city Amenities before what Citizens need",
    ),
    (
        "board_amenities_without_luxuries",
        "amenities",
        "per-city Amenities before luxuries and bankruptcy",
    ),
    (
        "board_amenities_needed",
        "amenities",
        "per-city Amenities its Citizens need",
    ),
    (
        "board_loyalty_per_turn",
        "loyalty/turn",
        "per-city Loyalty change",
    ),
    (
        "board_growth_threshold",
        "food",
        "Food for the next Citizen",
    ),
    (
        "board_city_strength",
        "strength",
        "City Center defence Strength",
    ),
    (
        "board_city_ranged_strength",
        "strength",
        "City Center ranged Strength",
    ),
    (
        "board_district_capacity",
        "districts",
        "specialty districts the Population allows",
    ),
    (
        "board_power_required",
        "power",
        "Power the buildings of a city ask for",
    ),
    (
        "board_item_cost",
        "production",
        "Production cost of each menu entry, once a turn",
    ),
    (
        "board_gold_price",
        "gold",
        "Gold price of each unit and building on the purchase menu",
    ),
    (
        "board_faith_price",
        "faith",
        "Faith price of each unit and building on the purchase menu",
    ),
    ("board_upgrade_gold", "gold", "Gold a unit's upgrade costs"),
    (
        "board_empire_science",
        "science/turn",
        "the seat's Science, from the game's own figure for each city",
    ),
    (
        "board_empire_culture",
        "culture/turn",
        "the seat's Culture, from the game's own figure for each city",
    ),
    (
        "board_empire_faith",
        "faith/turn",
        "the seat's Faith, from the game's own figure for each city",
    ),
    (
        "board_luxury_copies",
        "copies",
        "copies of each Luxury, against our own tiles, city-states and Great Merchants",
    ),
    ("board_trade_capacity", "routes", "Trade Route capacity"),
    ("board_spy_capacity", "spies", "Spy capacity"),
    (
        "board_unit_maintenance",
        "gold/turn",
        "upkeep of all units after discounts",
    ),
    (
        "board_city_maintenance",
        "gold/turn",
        "upkeep of all buildings and districts",
    ),
    ("board_governor_titles", "titles", "Governor Titles earned"),
    ("board_policy_slots", "slots", "policy slots of every kind"),
    ("board_domestic_tourists", "tourists", "domestic tourists"),
    ("board_military", "strength", "the seat's military Strength"),
    (
        "board_great_person_points",
        "points/turn",
        "Great Person points a turn, by class",
    ),
];

/// Every number both sides have for our seat on this turn.
pub fn board_numbers(state: &StateSnapshot, mirror: &LiveMirror) -> Vec<BoardNumber> {
    let told = &mirror.game;
    let game = without_answers(told);
    let mut out = Vec::new();
    let mut put = |name: &'static str, key: String, live: Option<f64>, ours: f64| {
        if let Some(live) = live.filter(|live| live.is_finite()) {
            out.push(BoardNumber {
                name,
                key,
                live,
                ours,
            });
        }
    };
    let player = &game.players[0];
    // A price that every city quotes alike is one reading, not ten.
    let mut quoted: BTreeSet<(&'static str, String, u64)> = BTreeSet::new();

    for held in &state.cities {
        let Some(&cid) = mirror.cid_of.get(&held.id) else {
            continue;
        };
        let Some(city) = game.cities.get(&cid).filter(|city| city.owner == 0) else {
            continue;
        };
        let key = || held.name.clone();
        put(
            "board_housing",
            key(),
            held.housing.filter(|housing| *housing >= 0.0),
            // The host drops the half a single Farm adds.
            game.city_housing(city).floor(),
        );
        put(
            "board_amenities",
            key(),
            Some(held.amenities),
            (game.city_amenities(city) - player.bankruptcy_amenity_penalty) as f64,
        );
        // Which of two equally needy cities a Luxury serves goes by turns past,
        // and a debt by how long it has lasted: neither is on the board. Every
        // other source is compared by itself.
        let taken = held.amenities_bankruptcy.max(0.0);
        let (supply, required) = state
            .seat
            .displayed_amenities(city, game.city_local_amenities(city));
        // The game's own page has the Grand Bazaar's among the luxuries.
        let bazaar = game.amenities_of_a_bazaar(city);
        put(
            "board_amenities_without_luxuries",
            key(),
            (held.amenities_luxuries >= 0.0)
                .then_some(held.amenities - held.amenities_luxuries + taken),
            (supply - bazaar) as f64,
        );
        put(
            "board_amenities_needed",
            key(),
            Some(held.amenities_needed),
            required as f64,
        );
        put(
            "board_loyalty_per_turn",
            key(),
            Some(held.loyalty_per_turn),
            game.city_loyalty_per_turn(city),
        );
        put(
            "board_growth_threshold",
            key(),
            Some(held.growth_threshold).filter(|food| *food > 0.0),
            game.growth_cost(city.pop),
        );
        put(
            "board_city_strength",
            key(),
            Some(held.defense),
            game.city_banner_strength(cid),
        );
        put(
            "board_city_ranged_strength",
            key(),
            held.ranged_strength.filter(|strength| *strength > 0.0),
            game.city_printed_ranged_strength(cid),
        );
        put(
            "board_district_capacity",
            key(),
            held.district_capacity.map(f64::from),
            game.city_specialty_district_capacity(city) as f64,
        );
        put(
            "board_power_required",
            key(),
            held.power.as_ref().and_then(|power| power.required),
            game.city_power_demand(city),
        );
        // A district's price is fixed on the turn it is placed, and a board
        // made from one frame does not know that turn.
        let placed: BTreeSet<String> = held
            .districts
            .iter()
            .filter(|district| !district.complete)
            .filter_map(|district| {
                super::civvis_node_name(&game.rules.districts, &district.kind, "DISTRICT_")
            })
            .map(|name| format!("district:{name}"))
            .collect();
        for (menu, entry) in told.host_buildable.get(&cid).into_iter().flatten() {
            let Some((item, live)) = item_of(&game, menu, city.pos).zip(entry.cost) else {
                continue;
            };
            if placed.contains(menu) {
                continue;
            }
            if quoted.insert(("board_item_cost", menu.clone(), live.to_bits())) {
                let ours = game.item_cost_for_city(0, cid, &item);
                put("board_item_cost", menu.clone(), Some(live), ours);
            }
        }
        for (menu, entry) in told.host_purchasable.get(&cid).into_iter().flatten() {
            for (name, currency, live) in [
                ("board_gold_price", "gold", entry.gold),
                ("board_faith_price", "faith", entry.faith),
            ] {
                let Some(live) = live else {
                    continue;
                };
                if !quoted.insert((name, menu.clone(), live.to_bits())) {
                    continue;
                }
                let ours = match item_of(&game, menu, city.pos) {
                    Some(Item::Unit { unit }) => game.unit_purchase_cost(0, cid, &unit, currency),
                    Some(Item::Building { building }) => {
                        game.building_purchase_cost(0, cid, &building, currency)
                    }
                    _ => None,
                };
                if let Some(ours) = ours {
                    put(name, menu.clone(), Some(live), ours);
                }
            }
        }
    }

    for held in &state.units {
        let Some((uid, unit)) = mirror
            .uid_of
            .get(&held.id)
            .and_then(|uid| Some((uid, game.units.get(uid)?)))
        else {
            continue;
        };
        let quote = told
            .host_unit_facts
            .get(uid)
            .and_then(|facts| facts.upgrade.as_ref());
        let Some((to, live)) = quote.and_then(|quote| Some((quote.to?, quote.cost?))) else {
            continue;
        };
        if let Some((gold, _)) = game.unit_upgrade_bill(unit, to) {
            put(
                "board_upgrade_gold",
                format!("{} to {to}", unit.kind),
                Some(live).filter(|cost| *cost > 0.0),
                gold,
            );
        }
    }

    let seat = || "seat".to_string();
    // The cities have rows of their own. With the game's figure for each of
    // them taken as given, what is left is the income paid to the player and
    // the percentages on the whole empire.
    let cities: Option<Vec<_>> = state.cities.iter().map(|held| held.yields).collect();
    if let Some(cities) = cities.filter(|cities| !cities.is_empty()) {
        let mut sum = crate::rules::Yields::default();
        for city in cities {
            sum.add(city);
        }
        let ours = game.empire_yields(0, sum);
        for (name, live, ours) in [
            ("board_empire_science", state.science, ours.science),
            ("board_empire_culture", state.culture, ours.culture),
            ("board_empire_faith", state.faith_per_turn, ours.faith),
        ] {
            put(name, seat(), live.filter(|rate| *rate >= 0.0), ours);
        }
    }
    if let Some(told) = &state.luxury_counts {
        let mut alone = game.clone();
        let host: &mut crate::game::HostMirror = &mut alone;
        host.observed_luxury_adjustments = Default::default();
        for (luxury, spec) in &alone.rules.resources {
            if spec.class != "luxury" {
                continue;
            }
            let live = told
                .iter()
                .find(|(civ6, _)| {
                    super::civvis_node_name(&alone.rules.resources, civ6, "RESOURCE_").as_deref()
                        == Some(luxury.as_str())
                })
                .map_or(0.0, |(_, copies)| *copies);
            let ours = f64::from(alone.resource_access_count(0, luxury.as_str()));
            if live > 0.0 || ours > 0.0 {
                put("board_luxury_copies", luxury.to_string(), Some(live), ours);
            }
        }
    }
    put(
        "board_trade_capacity",
        seat(),
        state.trade_capacity.map(|routes| routes as f64),
        game.trade_capacity(0) as f64,
    );
    put(
        "board_spy_capacity",
        seat(),
        state.spy_capacity.map(|spies| spies as f64),
        game.spy_capacity(0) as f64,
    );
    put(
        "board_unit_maintenance",
        seat(),
        state.unit_maintenance_total,
        game.unit_gold_maintenance(0),
    );
    put(
        "board_city_maintenance",
        seat(),
        state
            .building_maintenance_total
            .zip(state.district_maintenance_total)
            .map(|(buildings, districts)| buildings + districts),
        game.infrastructure_gold_maintenance(0),
    );
    put(
        "board_governor_titles",
        seat(),
        state.governor_points.map(|titles| titles as f64),
        game.governor_titles(0) as f64,
    );
    put(
        "board_policy_slots",
        seat(),
        Some(state.policy_slots as f64).filter(|slots| *slots > 0.0 && player.anarchy_turns == 0),
        {
            // By the rules alone: this asks how well they do.
            let slots = game.ruled_slots_under(0, player.government.as_deref());
            (slots.military + slots.economic + slots.diplomatic + slots.wildcard) as f64
        },
    );
    put(
        "board_domestic_tourists",
        seat(),
        Some(state.domestic_tourists),
        game.domestic_tourists(0) as f64,
    );
    put(
        "board_military",
        seat(),
        Some(state.military),
        game.military_power(0).floor(),
    );
    let earned = game.great_person_points_per_turn(0);
    for (class, live) in state.great_person_points_per_turn.iter().flatten() {
        let kind = class
            .trim_start_matches("GREAT_PERSON_CLASS_")
            .to_ascii_lowercase();
        let ours = earned.get(&kind).copied().unwrap_or(0.0);
        put("board_great_person_points", kind, Some(*live), ours);
    }
    out
}

#[cfg(test)]
mod tests;
