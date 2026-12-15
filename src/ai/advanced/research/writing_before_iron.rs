//! A short Campus unlock before an Iron upgrade the army cannot yet use.
//!
//! In 184227Z Persia had five Warriors at war on turn 34. Bronze Working
//! had revealed Iron, but none belonged to us. Writing cost 11 more Science,
//! Iron Working 60. The latter finished on turn 43 and Writing on turn 64.
//! This applies only to the direct upgrade goal. An Archer army routing
//! through Iron Working to Machinery still has a use for it without Iron.

use super::*;

impl AdvancedAi {
    pub(super) fn short_writing_before_iron(g: &Game, pid: usize) -> bool {
        let writing = crate::name!("writing");
        let iron = crate::name!("iron");
        let upgrade = crate::name!("iron_working");
        let player = &g.players[pid];
        if !player.techs.contains(&crate::name!("bronze_working"))
            || !player.techs.contains(&crate::name!("pottery"))
            || !player.boosted_techs.contains(&writing)
            || !Self::host_offers_research(g, pid, writing)
            || !g.resource_visible_to(pid, "iron")
            || g.strategic_stockpile(pid, iron) > 0.0
            || g.strategic_resource_rate(pid, "iron") > 0.0
        {
            return false;
        }
        let successor = g.player_unit_replacement(pid, crate::name!("swordsman"));
        let spec = &g.rules.units[successor];
        if spec.tech != Some(upgrade)
            || spec.requires_resource != Some(iron)
            || !g
                .unit_upgrade_price_to(pid, crate::name!("warrior"), successor)
                .is_some_and(|(_, bill)| bill > 0.0)
            || g.player_city_ids(pid).into_iter().any(|cid| {
                g.cities[&cid].owned_tiles.iter().any(|pos| {
                    g.map
                        .get(*pos)
                        .is_some_and(|tile| tile.resource == Some(iron))
                })
            })
        {
            return false;
        }
        // Native quotes already include Eurekas. Subtract banked credit
        // only on simulated boards and compare the same speed on both paths.
        let cost = |tech: Name| {
            g.host_remaining_research_cost(pid, tech)
                .unwrap_or_else(|| {
                    (g.tech_cost(tech.as_str())
                        - player
                            .banked_eurekas
                            .get(&tech)
                            .copied()
                            .unwrap_or_default())
                    .max(0.0)
                })
        };
        let left = cost(writing);
        left * 2.0 <= cost(upgrade)
            && left <= Self::seat_science_per_turn(g, pid) * g.standard_duration(6) as f64
    }
}

#[cfg(test)]
mod tests;
