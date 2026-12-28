//! What civilizations and their leaders add toward one kind of build.
//!
//! Each row is a trait whose modifier ends in `_PRODUCTION`, as the shipped
//! database has it. [`Game::leader_production_pct`] is the percentage
//! [`Game::item_prod_mult`] adds for it.
//!
//! `docs/FIDELITY.md`, "What a city puts into a build", has what the logged
//! games paid.

use super::*;

/// A row of the table. One civilization has one at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeaderProduction {
    /// Great Turkish Bombard: +50% toward siege units.
    Ottomans,
    /// Ta-Seti: +30% toward ranged units, including ships in BBG. Amanitore
    /// gains +20% toward districts and a further +20% with a Nubian Pyramid.
    Nubia,
    /// Harald Hardrada: +50% toward naval melee units.
    Hardrada,
    /// Hojo Tokimune: +100% toward Encampments, Holy Sites and Theater Squares.
    Hojo,
    /// Iteru: +15% toward districts on a river. (Wonders: `item_prod_mult`.)
    Egypt,
    /// Treasure Fleet: +25% toward districts off the Capital's continent,
    /// or at least eight tiles from the Capital in BBG.
    Spain,
    /// Pearl of the Danube: +50% toward districts across a river from the City
    /// Center, and toward the buildings in them.
    Hungary,
    /// Strength in Unity: +50% toward defensive buildings.
    Georgia,
    /// Grote Rivieren: +50% toward Flood Barriers. (Dams: `data/civs.json`.)
    Netherlands,
    /// Grand Tour: +20% toward Medieval, Renaissance and Industrial wonders.
    France,
}

impl LeaderProduction {
    fn of_civ(civ: &str) -> Option<Self> {
        Some(match civ {
            "Ottomans" => Self::Ottomans,
            "Nubia" => Self::Nubia,
            "Norway" => Self::Hardrada,
            "Japan" => Self::Hojo,
            "Egypt" => Self::Egypt,
            "Spain" => Self::Spain,
            "Hungary" => Self::Hungary,
            "Georgia" => Self::Georgia,
            "Netherlands" => Self::Netherlands,
            "France" => Self::France,
            _ => return None,
        })
    }

    /// The leader the row belongs to, where the civilization has more than one
    /// and the trait is the leader's. Each of them plays by default.
    fn leader(self) -> Option<&'static str> {
        match self {
            Self::Hardrada => Some("LEADER_HARDRADA"),
            Self::Hojo => Some("LEADER_HOJO"),
            _ => None,
        }
    }
}

impl Game {
    /// Whether `at` lies across a river from the city's center, beside it.
    fn across_the_river(&self, city: &City, at: Pos) -> bool {
        self.wdist(city.pos, at) == 1 && self.crosses_river(city.pos, at)
    }

    /// League traits that name a district family or all the buildings in one.
    /// These include leaders whose other modifiers are handled separately
    /// below, for example Eleanor of France still has Grand Tour.
    fn league_construction_pct(&self, pid: usize, item: &Item) -> Option<f64> {
        let civ = self.players[pid].civ.as_str();
        let leader = || self.observed_leader_types.get(&pid).map(String::as_str);
        let holy_site = crate::name!("holy_site");
        Some(match (civ, item) {
            ("America", Item::District { district, .. })
                if self.led_by_default(pid, civ, "LEADER_ABRAHAM_LINCOLN")
                    && matches!(
                        self.district_family(*district).as_str(),
                        "aqueduct" | "industrial_zone"
                    ) =>
            {
                100.0
            }
            ("Mali", Item::District { district, .. })
                if self.led_by_default(pid, civ, "LEADER_MANSA_MUSA")
                    && self.district_is_family(*district, holy_site) =>
            {
                10.0
            }
            ("Norway", Item::District { district, .. })
                if self.district_is_family(*district, holy_site) =>
            {
                50.0
            }
            (
                "Sweden" | "England" | "France" | "China" | "Mali" | "Norway",
                Item::Building { building },
            ) => {
                let family = self.district_family_of_building(*building);
                match (civ, family.as_str()) {
                    ("Sweden", "campus" | "industrial_zone" | "government_plaza") => 50.0,
                    ("England", "theater_square") if leader() == Some("LEADER_ELEANOR_ENGLAND") => {
                        100.0
                    }
                    ("France", "theater_square") if leader() == Some("LEADER_ELEANOR_FRANCE") => {
                        100.0
                    }
                    ("China", "encampment") if leader() == Some("LEADER_QIN_ALT") => 50.0,
                    ("Mali", "holy_site") if self.led_by_default(pid, civ, "LEADER_MANSA_MUSA") => {
                        10.0
                    }
                    ("Norway", "holy_site") if leader() == Some("LEADER_HARALD_ALT") => 25.0,
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    /// BBG's leader bonus checks the city center. Iteru separately checks
    /// the district tile, so either, both or neither bonus can apply.
    fn egypt_district_pct(&self, city: &City, district: Name, pos: Pos) -> f64 {
        let iteru = if self.map.get(pos).is_some_and(|tile| tile.has_river()) {
            15.0
        } else {
            0.0
        };
        if !self.base_ruleset.uses_bbg()
            || !self.map.get(city.pos).is_some_and(|tile| tile.has_river())
        {
            return iteru;
        }
        let leader = self
            .observed_leader_types
            .get(&city.owner)
            .map(String::as_str);
        match (leader, self.district_family(district).as_str()) {
            (None | Some("LEADER_CLEOPATRA"), "commercial_hub" | "theater_square")
            | (Some("LEADER_CLEOPATRA_ALT"), "campus" | "encampment")
            | (Some("LEADER_RAMSES"), "holy_site" | "industrial_zone") => iteru + 15.0,
            _ => iteru,
        }
    }

    /// Dido's `PRODUCTION_GOVERNMENT_DISTRICT`: +50% toward any district in the city
    /// with the Government Plaza. Part of the city's own Production
    /// ([`Game::order_production_pct`]).
    pub(super) fn government_plaza_district_pct(&self, city: &City) -> f64 {
        let pid = city.owner;
        let hers = self.players[pid].is_major()
            && self.owns_civ_unique(pid, "Phoenicia")
            && self
                .observed_leader_types
                .get(&pid)
                .is_none_or(|leader| leader == "LEADER_DIDO")
            && city
                .districts
                .keys()
                .any(|placed| self.district_is_family(*placed, crate::name!("government_plaza")));
        if hers {
            50.0
        } else {
            0.0
        }
    }

    /// The percentage `pid`'s civilization and leader add toward `item` in
    /// `city`.
    pub(super) fn leader_production_pct(&self, pid: usize, city: &City, item: &Item) -> f64 {
        let player = &self.players[pid];
        if !player.is_major() {
            return 0.0;
        }
        if self.base_ruleset.uses_bbg() {
            if let Some(bonus) = self.league_construction_pct(pid, item) {
                return bonus;
            }
        }
        if self.base_ruleset == BaseRuleset::CplPractice
            && player.civ == "Swahili"
            && matches!(item, Item::District { .. })
            && self.has_ability(pid, "suk_coral_construction")
            && self.on_the_coast(city.pos, &self.map.tiles[&city.pos])
        {
            return 25.0;
        }
        let Some(row) = LeaderProduction::of_civ(&player.civ) else {
            return 0.0;
        };
        if let (Some(leader), Some(observed)) = (row.leader(), self.observed_leader_types.get(&pid))
        {
            if observed != leader {
                return 0.0;
            }
        }
        match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                let class = self.rules.units[unit].promotion_class.as_str();
                match (row, class) {
                    (LeaderProduction::Ottomans, "siege")
                    | (LeaderProduction::Hardrada, "naval_melee") => 50.0,
                    (LeaderProduction::Nubia, "ranged") => 30.0,
                    (LeaderProduction::Nubia, "naval_ranged")
                        if self.base_ruleset.uses_bbg() && self.unit_era(unit) <= 7 =>
                    {
                        // BBG's eight production modifiers cover Ancient through Information.
                        30.0
                    }
                    _ => 0.0,
                }
            }
            Item::District { district, pos } => match row {
                LeaderProduction::Nubia => {
                    let pyramid = crate::name!("nubian_pyramid");
                    let bonus = if self.base_ruleset.uses_bbg() {
                        // The improvement grants the bonus to its own city.
                        city.owned_tiles.iter().any(|pos| {
                            let tile = &self.map.tiles[pos];
                            tile.improvement == Some(pyramid)
                                && !tile.pillaged
                                && tile.owner_city == Some(city.id)
                        })
                    } else {
                        self.nbrs(city.pos).into_iter().any(|beside| {
                            self.map
                                .get(beside)
                                .is_some_and(|tile| tile.improvement == Some(pyramid))
                        })
                    };
                    if bonus {
                        40.0
                    } else {
                        20.0
                    }
                }
                LeaderProduction::Hojo => {
                    let family = self.district_family(*district);
                    if matches!(
                        family.as_str(),
                        "encampment" | "holy_site" | "theater_square"
                    ) {
                        100.0
                    } else {
                        0.0
                    }
                }
                LeaderProduction::Egypt => self.egypt_district_pct(city, *district, *pos),
                LeaderProduction::Spain => {
                    let colony = if self.base_ruleset.uses_bbg() {
                        self.is_colony_ground(pid, city.pos)
                    } else {
                        self.on_foreign_continent(pid, city.pos)
                    };
                    if colony {
                        25.0
                    } else {
                        0.0
                    }
                }
                LeaderProduction::Hungary if self.across_the_river(city, *pos) => 50.0,
                _ => 0.0,
            },
            Item::Building { building } => {
                let spec = &self.rules.buildings[building];
                match row {
                    LeaderProduction::Georgia if spec.is_wall() => 50.0,
                    LeaderProduction::Netherlands if building == "flood_barrier" => 50.0,
                    LeaderProduction::Hungary
                        if spec.district.is_some_and(|wanted| {
                            let family = self.district_family(wanted);
                            city.districts.iter().any(|(placed, at)| {
                                self.district_is_family(*placed, family)
                                    && self.across_the_river(city, *at)
                            })
                        }) =>
                    {
                        50.0
                    }
                    _ => 0.0,
                }
            }
            Item::Wonder { wonder, .. } => match row {
                LeaderProduction::France if (2..=4).contains(&self.wonder_era(wonder)) => 20.0,
                _ => 0.0,
            },
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests;
