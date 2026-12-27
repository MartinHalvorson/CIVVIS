//! `strategic-mines-and-mills-boost-worked-industry` (opt-in): prices two core
//! Civ VI Builder efficiencies directly inside `improvement_value_with_parts`:
//!
//! 1. **Industrial Zone Adjacency Lift:** a Mine or Quarry strictly adjacent
//!    (`wdist == 1`) to one of our standing Industrial Zones grants permanent
//!    +1 Industrial Zone adjacency (+2 with Craftsmen/Five-Year Plan, +4 with
//!    a Coal Power Plant) on top of the tile's own Production.
//! 2. **Active-Worker Immediate Payoff:** an unimproved tile currently worked
//!    by a citizen delivers its yields on this very turn instead of sitting
//!    idle on Ring 3; production improvements (`mine`, `lumber_mill`, `quarry`,
//!    `pasture`, `camp`, `fishing_boats`) on an unimproved worked tile earn a
//!    sharp priority lift so Builders upgrade worked production tiles first.
//!
//! Directly targets the proven `+20% Production` (+23 wins) #1 economy lever
//! across every city, lane, and map type.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `strategic-mines-and-mills-boost-worked-industry:`.

use super::*;

impl AdvancedAi {
    /// Additional Builder job value for Industrial Zone-adjacent Mines/Quarries
    /// and for improving currently worked unimproved tiles first. Zero when off
    /// or frozen.
    pub(super) fn worked_industry_improvement_bonus(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
        improvement: &str,
    ) -> f64 {
        if !self.strategic_mines_and_mills_boost_worked_industry || !self.plays_planning_rules() {
            return 0.0;
        }
        let Some(cid) = tile.owner_city else {
            return 0.0;
        };
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        if city.owner != pid {
            return 0.0;
        }

        let mut bonus = 0.0;

        // 1. Mine or Quarry bordering a standing Industrial Zone of ours.
        if matches!(improvement, "mine" | "quarry") {
            let borders_iz = g.map.neighbors(pos).into_iter().any(|n| {
                g.map.get(n).is_some_and(|nt| {
                    nt.owner_city
                        .and_then(|oc| g.cities.get(&oc))
                        .is_some_and(|c| c.owner == pid)
                        && nt
                            .district
                            .is_some_and(|d| g.district_family(d) == "industrial_zone")
                })
            });
            if borders_iz {
                let multiplied = city.buildings.contains(&crate::name!("coal_power_plant"))
                    || g.players[pid]
                        .policies
                        .iter()
                        .any(|p| matches!(p.as_str(), "craftsmen" | "five_year_plan"));
                bonus += if multiplied { 22.0 } else { 14.0 };
            }
        }

        // 2. Unimproved tile currently worked by a citizen of this city.
        if tile.improvement.is_none() || tile.pillaged {
            let is_worked = g.observed_city_worked_tiles.get(&cid).map_or_else(
                || g.city_citizen_plan(cid).worked_tiles.contains(&pos),
                |worked| worked.contains(&pos),
            );
            if is_worked {
                let prod_job = matches!(
                    improvement,
                    "mine" | "lumber_mill" | "quarry" | "pasture" | "camp" | "fishing_boats"
                );
                bonus += if prod_job { 10.0 } else { 6.0 };
            }
        }

        bonus
    }
}

#[cfg(test)]
mod tests;
