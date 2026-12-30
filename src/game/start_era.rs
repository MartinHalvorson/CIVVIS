//! What a game that opens past the Ancient era gives everybody: the shipped `StartEras`
//! table and the rows that hang off each of its eras (`MajorStartingUnits`,
//! `BonusMinorStartingUnits`, `StartingBuildings`, `StartingBoostedTechnologies`,
//! `StartingBoostedCivics`), as the installed library reads them (docs/FIDELITY.md,
//! "Games that open in a later era").

use super::*;

/// Where a unit of the opening stands.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Place {
    /// On the start tile, or by it if one of its kind has that.
    Start,
    /// By the start tile (`NotStartTile`).
    Beside,
    /// Not on the map yet: the next city founded brings one (`OnDistrictCreated`).
    City,
}
use Place::{Beside, City as WithACity, Start};

/// A pair is for a player's first city and for each later one, or for a civilization and for
/// a city-state.
pub(super) struct StartEra {
    pub gold: u32,
    pub faith: u32,
    /// `StartEras_XP2.DiploVP`.
    pub victory_points: i64,
    population: [i32; 2],
    amenities: [i64; 2],
    housing: [i64; 2],
    /// Percent on the growth of every city, and percent off buildings, projects and
    /// Wonders, and off districts, all game long.
    pub growth: f64,
    production: i64,
    districts: i64,
    /// What the strongest melee and ranged unit a player ever trained counts as from the
    /// start, which is what its cities defend and strike with.
    melee: [f64; 2],
    ranged: [f64; 2],
    /// Tiles a new city of a civilization has beyond the usual six.
    pub tiles: usize,
    /// `ObsoleteReligion`: no Great Prophet is ever offered, so nobody founds a religion.
    no_religion: bool,
    pub units: &'static [(&'static str, usize, Place)],
    /// The kind the computer players' extra soldiers are of.
    pub soldier: &'static str,
    pub city_state_units: &'static [&'static str],
    /// The same for city-states, from Emperor up.
    pub city_state_soldier: &'static str,
    /// Put up in every city, with those of the eras before.
    buildings: &'static [&'static str],
    boosts: &'static [&'static str],
}

/// Ancient to Information. A game that opens in the Future has the Information era's: the
/// shipped table ends there.
static ERAS: [StartEra; 8] = [
    StartEra {
        gold: 10,
        faith: 0,
        victory_points: 0,
        population: [1, 1],
        amenities: [0, 0],
        housing: [0, 0],
        growth: 0.0,
        production: 0,
        districts: 0,
        melee: [20.0, 25.0],
        ranged: [0.0, 0.0],
        tiles: 0,
        no_religion: false,
        units: &[("settler", 1, Start), ("warrior", 1, Beside)],
        soldier: "warrior",
        city_state_units: &["warrior", "warrior"],
        city_state_soldier: "warrior",
        buildings: &[],
        boosts: &[],
    },
    StartEra {
        gold: 110,
        faith: 10,
        victory_points: 0,
        population: [4, 1],
        amenities: [1, 0],
        housing: [2, 0],
        growth: 10.0,
        production: 0,
        districts: 20,
        melee: [35.0, 40.0],
        ranged: [0.0, 0.0],
        tiles: 1,
        no_religion: false,
        units: &[
            ("settler", 1, Start),
            ("builder", 1, Start),
            ("scout", 1, Beside),
            ("spearman", 1, Start),
        ],
        soldier: "spearman",
        city_state_units: &["warrior", "spearman"],
        city_state_soldier: "warrior",
        buildings: &[],
        boosts: &[
            "celestial_navigation",
            "horseback_riding",
            "iron_working",
            "drama_poetry",
            "political_philosophy",
        ],
    },
    StartEra {
        gold: 210,
        faith: 20,
        victory_points: 0,
        population: [4, 2],
        amenities: [1, 0],
        housing: [2, 1],
        growth: 10.0,
        production: 10,
        districts: 40,
        melee: [35.0, 35.0],
        ranged: [25.0, 25.0],
        tiles: 2,
        no_religion: false,
        units: &[
            ("settler", 2, Start),
            ("builder", 2, WithACity),
            ("trader", 1, WithACity),
            ("scout", 1, Beside),
            ("spearman", 1, WithACity),
            ("archer", 1, Start),
        ],
        soldier: "spearman",
        city_state_units: &["builder", "spearman", "archer"],
        city_state_soldier: "swordsman",
        buildings: &["monument"],
        boosts: &[
            "military_tactics",
            "apprenticeship",
            "education",
            "naval_tradition",
            "feudalism",
        ],
    },
    StartEra {
        gold: 250,
        faith: 20,
        victory_points: 0,
        population: [7, 2],
        amenities: [3, 0],
        housing: [5, 1],
        growth: 20.0,
        production: 10,
        districts: 60,
        melee: [50.0, 50.0],
        ranged: [40.0, 40.0],
        tiles: 3,
        no_religion: false,
        units: &[
            ("settler", 2, Start),
            ("builder", 2, WithACity),
            ("trader", 1, WithACity),
            ("skirmisher", 2, Beside),
            ("pikeman", 2, WithACity),
            ("crossbowman", 1, Start),
        ],
        soldier: "pikeman",
        city_state_units: &["builder", "pikeman", "crossbowman"],
        city_state_soldier: "swordsman",
        buildings: &["granary", "walls", "library", "shrine", "grove"],
        boosts: &[
            "cartography",
            "mass_production",
            "banking",
            "humanism",
            "diplomatic_service",
            "mercantilism",
            "the_enlightenment",
        ],
    },
    StartEra {
        gold: 360,
        faith: 400,
        victory_points: 4,
        population: [7, 4],
        amenities: [3, 1],
        housing: [5, 2],
        growth: 20.0,
        production: 20,
        districts: 80,
        melee: [50.0, 50.0],
        ranged: [40.0, 40.0],
        tiles: 4,
        no_religion: true,
        units: &[
            ("settler", 2, Start),
            ("builder", 2, WithACity),
            ("trader", 1, WithACity),
            ("pike_and_shot", 2, WithACity),
            ("skirmisher", 2, Beside),
            ("crossbowman", 2, Start),
        ],
        soldier: "pike_and_shot",
        city_state_units: &["builder", "trader", "pike_and_shot", "crossbowman"],
        city_state_soldier: "musketman",
        buildings: &[
            "arena",
            "lighthouse",
            "market",
            "temple",
            "amphitheater",
            "consulate",
        ],
        boosts: &[
            "scientific_theory",
            "ballistics",
            "military_science",
            "rifling",
            "colonialism",
            "nationalism",
        ],
    },
    StartEra {
        gold: 485,
        faith: 800,
        victory_points: 6,
        population: [10, 4],
        amenities: [4, 0],
        housing: [8, 2],
        growth: 30.0,
        production: 20,
        districts: 100,
        melee: [50.0, 50.0],
        ranged: [60.0, 60.0],
        tiles: 5,
        no_religion: true,
        units: &[
            ("settler", 3, Start),
            ("builder", 3, WithACity),
            ("trader", 2, WithACity),
            ("ranger", 3, Beside),
            ("pike_and_shot", 3, WithACity),
            ("field_cannon", 2, Start),
        ],
        soldier: "ranger",
        city_state_units: &["builder", "trader", "pike_and_shot", "field_cannon"],
        city_state_soldier: "musketman",
        buildings: &["medieval_walls", "university", "workshop"],
        boosts: &[
            "flight",
            "replaceable_parts",
            "steel",
            "refining",
            "mobilization",
        ],
    },
    StartEra {
        gold: 550,
        faith: 1600,
        victory_points: 10,
        population: [10, 6],
        amenities: [4, 2],
        housing: [8, 4],
        growth: 30.0,
        production: 30,
        districts: 120,
        melee: [70.0, 70.0],
        ranged: [60.0, 60.0],
        tiles: 6,
        no_religion: true,
        units: &[
            ("settler", 3, Start),
            ("builder", 3, WithACity),
            ("trader", 2, WithACity),
            ("ranger", 3, Beside),
            ("at_crew", 3, WithACity),
            ("field_cannon", 3, Start),
        ],
        soldier: "at_crew",
        city_state_units: &["builder", "trader", "infantry", "field_cannon"],
        city_state_soldier: "infantry",
        buildings: &["renaissance_walls", "bank", "shipyard", "chancery"],
        boosts: &["combined_arms", "plastics", "computers"],
    },
    StartEra {
        gold: 710,
        faith: 2400,
        victory_points: 14,
        population: [13, 6],
        amenities: [6, 2],
        housing: [11, 4],
        growth: 40.0,
        production: 30,
        districts: 140,
        melee: [70.0, 70.0],
        ranged: [75.0, 75.0],
        tiles: 7,
        no_religion: true,
        units: &[
            ("settler", 4, Start),
            ("builder", 4, WithACity),
            ("trader", 2, WithACity),
            ("spec_ops", 3, Beside),
            ("at_crew", 4, WithACity),
            ("machine_gun", 3, Start),
        ],
        soldier: "at_crew",
        city_state_units: &["builder", "trader", "infantry", "machine_gun"],
        city_state_soldier: "infantry",
        buildings: &["sewer", "zoo", "ferris_wheel", "aquarium"],
        boosts: &["guidance_systems"],
    },
];

impl Game {
    /// The row of the era this game opened in. An arena's two sides have the army it deals
    /// them and nothing else.
    pub(super) fn opening_era(&self) -> &'static StartEra {
        if self.start_era == 0 || self.is_arena() {
            return &ERAS[0];
        }
        &ERAS[self.start_era.min(ERAS.len() - 1)]
    }

    /// How many religions the game may see: the map's number, and none in a game that opens
    /// in the Industrial era or later.
    pub fn max_religions(&self) -> usize {
        if self.opening_era().no_religion {
            return 0;
        }
        self.map_size().max_religions
    }

    /// Whether cities are founded with more than one Citizen and a bare City Center.
    pub(super) fn opens_in_a_later_era(&self) -> bool {
        self.start_era != 0 && !self.is_arena()
    }

    /// What the tables of the older rule sets have in the place of a unit that an expansion
    /// brought.
    pub(super) fn opening_kind(&self, kind: &'static str) -> &'static str {
        let before = match kind {
            "skirmisher" => "scout",
            "pike_and_shot" => "pikeman",
            "spec_ops" => "ranger",
            _ => return kind,
        };
        if self.rules.units.contains_key(Name::new(kind)) {
            kind
        } else {
            before
        }
    }

    /// Which of a pair of columns `city` has: a player's first city the Capital's, and it keeps
    /// them whoever takes it. A city-state has no other.
    fn start_column(&self, city: &City) -> usize {
        usize::from(!city.is_capital && !self.players[city.original_owner].is_city_state())
    }

    pub(super) fn start_population(&self, city: &City) -> i32 {
        self.opening_era().population[self.start_column(city)]
    }

    pub(super) fn start_housing(&self, city: &City) -> f64 {
        self.opening_era().housing[self.start_column(city)] as f64
    }

    pub(super) fn start_amenities(&self, city: &City) -> i64 {
        self.opening_era().amenities[self.start_column(city)]
    }

    /// The strongest melee and ranged unit `pid` counts as having trained before the first turn
    /// (library `a2c8e8`, `a2c9bc`). A city-state of the Ancient era has 25, not its Warriors'
    /// 20: its bare city defends with 15, 3 for the Palace and 1 for each Envoy of the largest
    /// delegation. That is what 2,618 of 3,431 logged banners up to turn 60 read, and none less.
    pub(super) fn start_strengths(&self, pid: usize) -> (f64, f64) {
        let player = &self.players[pid];
        if player.is_barbarian {
            return (0.0, 0.0);
        }
        let (era, column) = (self.opening_era(), usize::from(player.is_minor));
        (era.melee[column], era.ranged[column])
    }

    /// What `item` costs in a game that opened late, `price` being what it costs at this game
    /// speed. The game takes the percentage off in 256ths (library `2b0304`, `95cf00`).
    pub(in crate::game) fn price_after_a_late_start(&self, item: &Item, price: f64) -> f64 {
        let era = self.opening_era();
        let (percent, least) = match item {
            Item::Building { .. } | Item::Wonder { .. } | Item::Project { .. } => {
                (era.production, 0.0)
            }
            Item::District { .. } => (era.districts, 1.0),
            _ => return price,
        };
        if percent == 0 || !price.is_finite() {
            return price;
        }
        let share = ((100 - percent) * 256).div_euclid(100) as f64;
        (price * share / 256.0).floor().max(least)
    }

    /// The boosts everybody opens with.
    pub(super) fn grant_start_boosts(&mut self) {
        for pid in 0..self.players.len() {
            if self.players[pid].is_barbarian {
                continue;
            }
            for boost in self.opening_era().boosts {
                let node = Name::new(boost);
                if self.rules.techs.contains_key(node) {
                    self.grant_eureka(pid, node);
                } else if self.rules.civics.contains_key(node) {
                    self.grant_civic_inspiration(pid, node);
                }
            }
        }
    }

    /// The start era's buildings of the district `family` (the City Center's when the city is
    /// founded) go up in `cid` the moment that district stands, those the city may build.
    pub(super) fn put_up_start_buildings(&mut self, cid: u32, family: Name) {
        if self.start_era == 0 || self.is_arena() {
            return;
        }
        let owner = self.cities[&cid].owner;
        let eras = &ERAS[..=self.start_era.min(ERAS.len() - 1)];
        for building in eras.iter().flat_map(|era| era.buildings) {
            let building = Name::new(building);
            let is_here = |spec: &crate::rules::BuildingSpec| {
                let its = spec.district.map(|it| self.rules.district_family_of(it));
                its == Some(family)
            };
            if !self.rules.buildings.get(building).is_some_and(is_here) {
                continue;
            }
            let theirs = city::Menu::of(self, owner, cid).buildings().find(|&own| {
                own == building || self.rules.buildings[&own].replaces == Some(building)
            });
            if let Some(theirs) = theirs {
                self.put_up_complete(cid, theirs);
            }
        }
    }
}

#[cfg(test)]
mod tests;
