//! What a build returns, in Production a turn: the arithmetic behind the
//! queue and Builder claims of [`super`].
//!
//! Every yield is read in one currency ([`worth`]), so that a Library, a
//! Factory and a trade route can stand in one list. A build that reaches past
//! its own city, a Factory or a power plant, is credited with every city it
//! would newly supply and with nothing for one already supplied, because
//! those yields do not stack.

use crate::game::{City, Game, Item};
use crate::name::Name;
use crate::rules::{BuildingSpec, Yields};
use crate::shared_sort::SharedSort;
use crate::Pos;

/// How far a Factory's Production and a plant's power carry.
const REGION: i32 = 6;
/// What a domestic trade route pays a turn: 2.7 Production and 2.7 Food each,
/// measured at turn 100 of an Online game.
const ROUTE: f64 = 4.0;
/// What an Industrial Zone's Great Engineer points are counted at.
const ENGINEER: f64 = 1.0;
/// Housing short of which one more point still speeds growth.
const TIGHT_HOUSING: f64 = 2.0;
/// What a point of Science or Culture is worth in Production by default.
pub(super) const LEARNING: f64 = 0.6;
/// Fuel in hand short of which a plant would stand dark.
const PLANT_FUEL: f64 = 2.0;

/// A yield bundle in Production, a point of Science or Culture counted at
/// `learning`. Food becomes citizens who work tiles, and Gold buys at about
/// four to one but cannot be spent everywhere.
pub(super) fn worth(y: Yields, learning: f64) -> f64 {
    y.production + 0.5 * y.food + 0.3 * y.gold + learning * (y.science + y.culture) + 0.2 * y.faith
}

/// A build's gain a turn once it stands, and the Production it still costs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Return {
    pub(super) gain: f64,
    pub(super) cost: f64,
}

impl Return {
    /// Turns until the build has paid for itself in a city that makes `made`
    /// a turn. Half the building time counts: the city can use the turns
    /// for something else, but the yield starts only when it is done.
    pub(super) fn payback(&self, made: f64) -> f64 {
        self.cost / made.max(1.0) * 0.5 + self.cost / self.gain
    }
}

/// The empire's cities, its Factories and its fuelled plants, each industrial
/// building at the tile it reaches from, and what it counts learning at.
#[derive(Default)]
pub(super) struct Works {
    cities: Vec<(u32, Pos)>,
    /// The zone's tile and the Production it sends each city now.
    factories: Vec<(Pos, f64)>,
    plants: Vec<Pos>,
    /// What a point of Science or Culture is worth in Production.
    learning: f64,
    /// Opt-in `production-first-prices-shipyards-traders-and-regions`.
    pub(super) shipyards_traders_regions: bool,
}

impl Works {
    pub(super) fn read(g: &Game, pid: usize, learning: f64) -> Works {
        let mut works = Works {
            learning,
            ..Works::default()
        };
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            works.cities.push((cid, city.pos));
            let Some((_, zone)) = zone(g, city) else {
                continue;
            };
            for building in &city.buildings {
                let spec = &g.rules.buildings[building];
                if is(spec, *building, "factory") {
                    let sent = spec.yields.production
                        + if g.city_is_powered(city) {
                            powered(spec)
                        } else {
                            0.0
                        };
                    works.factories.push((zone, sent));
                } else if fuel(*building)
                    .is_some_and(|fuel| g.strategic_stockpile(pid, Name::new(fuel)) > 0.0)
                {
                    works.plants.push(zone);
                }
            }
        }
        works
    }

    /// The Factory Production that reaches a city at `pos` now.
    fn supplied(&self, g: &Game, pos: Pos) -> f64 {
        self.factories
            .iter()
            .filter(|(zone, _)| g.wdist(*zone, pos) <= REGION)
            .map(|(_, sent)| *sent)
            .fold(0.0, f64::max)
    }

    /// The cities that stand in reach of `zone`.
    fn in_reach<'a>(&'a self, g: &'a Game, zone: Pos) -> impl Iterator<Item = Pos> + 'a {
        self.cities
            .iter()
            .map(|(_, pos)| *pos)
            .filter(move |pos| g.wdist(zone, *pos) <= REGION)
    }
}

fn is(spec: &BuildingSpec, name: Name, family: &str) -> bool {
    spec.replaces.unwrap_or(name) == family
}

fn powered(spec: &BuildingSpec) -> f64 {
    spec.effects
        .get("powered_production")
        .copied()
        .unwrap_or(0.0)
}

/// What a power plant burns.
fn fuel(building: Name) -> Option<&'static str> {
    match building.as_str() {
        "coal_power_plant" => Some("coal"),
        "oil_power_plant" => Some("oil"),
        "nuclear_power_plant" => Some("uranium"),
        _ => None,
    }
}

/// `city`'s Industrial Zone and its tile.
fn zone(g: &Game, city: &City) -> Option<(Name, Pos)> {
    city.districts
        .iter()
        .find(|(name, _)| g.district_family(**name) == "industrial_zone")
        .map(|(name, pos)| (*name, *pos))
}

/// What the improvements a Builder could lay would add, best first: one entry
/// for each tile a citizen works bare or pillaged.
pub(super) fn builder_jobs(g: &Game, pid: usize) -> Vec<f64> {
    let mut jobs: Vec<f64> = g
        .player_city_ids(pid)
        .into_iter()
        .flat_map(|cid| g.city_citizen_plan(cid).worked_tiles.clone())
        .filter(|pos| {
            g.map.get(*pos).is_some_and(|tile| {
                tile.district.is_none() && (tile.improvement.is_none() || tile.pillaged)
            })
        })
        .map(|pos| {
            g.valid_improvements(pid, pos)
                .into_iter()
                .filter(|name| g.rules.improvements[name].builder_buildable)
                .map(|name| {
                    worth(g.improvement_yield_change(pid, pos, name), LEARNING)
                        + 0.5 * g.rules.improvements[name].housing
                })
                .fold(0.0, f64::max)
        })
        .filter(|gain| *gain > 0.0)
        .collect();
    jobs.sort_by_shared(|a, b| b.total_cmp(a));
    jobs
}

/// The yield `more` Amenities would free in `cid`.
pub(super) fn cheer(g: &Game, cid: u32, more: f64, learning: f64) -> f64 {
    let factor = |surplus: i64| match surplus {
        5.. => 1.2,
        3..=4 => 1.1,
        0..=2 => 1.0,
        -2..=-1 => 0.9,
        -4..=-3 => 0.8,
        -6..=-5 => 0.7,
        _ => 0.6,
    };
    let now = g.city_amenity_surplus(&g.cities[&cid]);
    let mut yields = g.city_yields(cid);
    // Amenities move growth, not the Food a tile gives.
    yields.food = 0.0;
    worth(yields, learning) * (factor(now + more as i64) / factor(now) - 1.0)
}

/// What `item` would return in `cid`, or `None` for a build this arithmetic
/// does not price (units, projects, wonders, walls) and for one that adds
/// nothing.
pub(super) fn item_return(
    g: &Game,
    pid: usize,
    cid: u32,
    item: &Item,
    works: &Works,
) -> Option<Return> {
    let (gain, more) = match item {
        Item::Building { building } => (building_gain(g, pid, cid, *building, works)?, 0.0),
        Item::District { district, pos } => {
            district_gain(g, pid, cid, *district, *pos, works.learning)?
        }
        Item::Unit { unit }
            if works.shipyards_traders_regions
                && *unit == "trader"
                && super::super::production_first_prices_shipyards_traders_and_regions::has_open_trade_route_slot(g, pid, cid) =>
        {
            (ROUTE, 0.0)
        }
        _ => return None,
    };
    let left = g.item_remaining_cost_for_city(pid, cid, item);
    (gain > 0.0).then_some(Return {
        gain,
        cost: (left + more).max(1.0),
    })
}

fn building_gain(g: &Game, pid: usize, cid: u32, building: Name, works: &Works) -> Option<f64> {
    let city = &g.cities[&cid];
    let spec = &g.rules.buildings[&building];
    let mut yields = spec.yields;
    let mut gain = 0.0;
    if is(spec, building, "factory") {
        let (_, at) = zone(g, city)?;
        let lit = works
            .plants
            .iter()
            .any(|plant| g.wdist(*plant, city.pos) <= REGION);
        let sends = yields.production + if lit { powered(spec) } else { 0.0 };
        gain += works
            .in_reach(g, at)
            .map(|pos| (sends - works.supplied(g, pos)).max(0.0))
            .sum::<f64>();
        yields.production = 0.0;
    } else if let Some(fuel) = fuel(building) {
        if g.strategic_stockpile(pid, Name::new(fuel)) < PLANT_FUEL {
            return None;
        }
        gain += plant_gain(g, city, spec, works)?;
    } else if is(spec, building, "market") || is(spec, building, "lighthouse") {
        let duplicate_slot = works.shipyards_traders_regions
            && ((is(spec, building, "market")
                && super::super::production_first_prices_shipyards_traders_and_regions::city_has_building_family(g, city, "lighthouse"))
                || (is(spec, building, "lighthouse")
                    && super::super::production_first_prices_shipyards_traders_and_regions::city_has_building_family(g, city, "market")));
        if !duplicate_slot {
            gain += ROUTE;
        }
    }
    if works.shipyards_traders_regions {
        yields.add(
            super::super::production_first_prices_shipyards_traders_and_regions::coastal_building_extra_yields(
                g, cid, spec,
            ),
        );
        if let Some(&elec_culture) = spec.effects.get("electricity_culture") {
            if g.players[pid].techs.contains(&Name::new("electricity")) {
                if let Some((_, at)) = zone(g, city) {
                    let count = works.in_reach(g, at).count() as f64;
                    yields.culture += elec_culture * count;
                }
            }
        }
    }
    gain += worth(yields, works.learning);
    if spec.amenity > 0.0 {
        if works.shipyards_traders_regions && spec.regional_range > 0 {
            let origin =
                super::super::production_first_prices_shipyards_traders_and_regions::building_district_pos(
                    g, city, spec,
                );
            let family = spec.replaces.unwrap_or(building).as_str();
            let powered_bonus = if g.city_is_powered(city) {
                spec.effects.get("powered_amenity").copied().unwrap_or(0.0)
            } else {
                0.0
            };
            let total_amenity = spec.amenity + powered_bonus;
            for &(other_cid, other_pos) in &works.cities {
                if g.wdist(origin, other_pos) > spec.regional_range {
                    continue;
                }
                let already_covered = other_cid != cid
                    && super::super::production_first_prices_shipyards_traders_and_regions::city_has_building_family(
                        g,
                        &g.cities[&other_cid],
                        family,
                    );
                if !already_covered {
                    gain += cheer(g, other_cid, total_amenity, works.learning);
                }
            }
        } else {
            gain += cheer(g, cid, spec.amenity, works.learning);
        }
    }
    if spec.housing > 0.0 && g.city_housing_headroom(city) < TIGHT_HOUSING {
        gain += spec.housing.min(3.0);
    }
    Some(gain)
}

/// A plant lights the Factories in its reach, and one that pays its zone's
/// adjacency pays that too.
fn plant_gain(g: &Game, city: &City, spec: &BuildingSpec, works: &Works) -> Option<f64> {
    let (name, at) = zone(g, city)?;
    let full = g
        .rules
        .buildings
        .get("factory")
        .map_or(0.0, |factory| factory.yields.production + powered(factory));
    let dark = |pos: Pos| {
        let now = works.supplied(g, pos);
        (now > 0.0
            && works.factories.iter().any(|(factory, _)| {
                g.wdist(*factory, pos) <= REGION && g.wdist(*factory, at) <= REGION
            }))
        .then_some((full - now).max(0.0))
    };
    let mut gain: f64 = works.in_reach(g, at).filter_map(dark).sum();
    if spec
        .effects
        .contains_key("production_equal_industrial_adjacency")
    {
        gain += g.district_yields(name, at).production;
    }
    Some(gain)
}

/// A district's own yields with those of the first building it opens, and
/// what that building adds to the bill.
fn district_gain(
    g: &Game,
    pid: usize,
    cid: u32,
    district: Name,
    pos: Pos,
    learning: f64,
) -> Option<(f64, f64)> {
    let bill = |item: Item| g.item_cost_for_city(pid, cid, &item);
    let building = |name: &str| {
        bill(Item::Building {
            building: Name::new(name),
        })
    };
    let trader = || {
        bill(Item::Unit {
            unit: crate::name!("trader"),
        })
    };
    let first = |name: &str| worth(g.rules.buildings[&Name::new(name)].yields, learning);
    let own = worth(g.district_yields(district, pos), learning);
    match g.district_family(district).as_str() {
        "industrial_zone" => Some((own + first("workshop") + ENGINEER, building("workshop"))),
        "campus" => Some((own + first("library"), building("library"))),
        "commercial_hub" => Some((own + first("market") + ROUTE, building("market") + trader())),
        "harbor" => Some((
            own + first("lighthouse") + ROUTE,
            building("lighthouse") + trader(),
        )),
        "entertainment_complex" => Some((cheer(g, cid, 3.0, learning), building("arena"))),
        "aqueduct" if g.city_housing_headroom(&g.cities[&cid]) < TIGHT_HOUSING => Some((3.0, 0.0)),
        _ => None,
    }
}
