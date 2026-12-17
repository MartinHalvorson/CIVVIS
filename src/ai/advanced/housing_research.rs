//! `housing-research-2`: buy a usable housing unlock for a capped empire.
//!
//! V1 considers only two district names and their printed technology prices.
//! That misses Pottery's Granary and Sanitation's Sewer, and pursues Engineering
//! even when none of the capped cities has an Aqueduct site. V2 keeps the same
//! empire-wide trigger and research priority, but checks the construction the
//! missing research would actually enable. Known housing is production's job.

use super::{AdvancedAi, HOUSING_CARD_HEADROOM};
use crate::game::{Game, Item};
use crate::name::Name;
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
enum HousingUnlock {
    Building(Name),
    District(Name),
}

impl HousingUnlock {
    fn tech(self, g: &Game) -> Option<Name> {
        match self {
            Self::Building(name) => g.rules.buildings[name].tech,
            Self::District(name) => g.rules.districts[name].tech,
        }
    }

    /// Construction legality belongs to the engine: this includes the civ's
    /// replacement, prerequisites, district capacity, placement and host vetoes.
    fn usable_gain(self, g: &Game, pid: usize, cid: u32) -> f64 {
        match self {
            Self::Building(building) => {
                if g.can_produce(pid, cid, &Item::Building { building }) {
                    g.rules.buildings[building].housing
                } else {
                    0.0
                }
            }
            Self::District(district) => g
                .district_sites(cid, district)
                .into_iter()
                .filter(|pos| {
                    g.can_produce(
                        pid,
                        cid,
                        &Item::District {
                            district,
                            pos: *pos,
                        },
                    )
                })
                .map(|pos| {
                    let water = if g.district_family(district) == "aqueduct" {
                        g.aqueduct_housing_gain(&g.cities[&cid])
                    } else {
                        0.0
                    };
                    g.district_housing(district.as_str(), pos) + water
                })
                .fold(0.0, f64::max),
        }
    }
}

impl AdvancedAi {
    fn housing_research_path_cost(g: &Game, pid: usize, missing: &BTreeSet<Name>) -> f64 {
        let cost: f64 = missing.iter().map(|&tech| g.science_left(pid, tech)).sum();
        // Overflow is a shared research bank, not a discount for every node.
        (cost - g.players[pid].research_overflow).max(0.0)
    }
}

#[cfg(test)]
mod tests;
