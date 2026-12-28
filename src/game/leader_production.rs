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
    /// Treasure Fleet: +25% toward districts off the Capital's continent.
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
                LeaderProduction::Egypt
                    if self.map.get(*pos).is_some_and(|tile| tile.has_river()) =>
                {
                    15.0
                }
                LeaderProduction::Spain if self.on_foreign_continent(pid, city.pos) => 25.0,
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
