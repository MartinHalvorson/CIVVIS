//! `siege-encirclement-blocks-city-healing` (opt-in): positions Front slots
//! around a besieged enemy city to complete Zone-of-Control encirclement and
//! put the city under siege (`city_under_siege`), blocking its +20 HP/turn
//! healing.
//!
//! Currently `battle_planner.rs` restricts every Front slot to `our_side(tile)`,
//! clumping melee and cavalry units on one side of the target city while its
//! far flank stays open and heals +20 HP/turn indefinitely. When attacking an
//! enemy city without `city_siege_immunity` and fielding at least 2 Front
//! units, this rule greedily picks ring-1 tiles maximizing passable ring ZOC
//! coverage (2 units on opposite hexes cover all 6 ring tiles) while breaking
//! ties by tile defense bonus, river cover, and proximity to our anchor.
//!
//! 100% Civ VI tournament tactical rule; off by default (`AdvancedAi::legacy()`
//! and frozen rival chairs stay bit-identical).

use std::collections::BTreeSet;

use super::*;
use crate::shared_sort::SharedSort;

const ENCIRCLEMENT_RIVER_BONUS: f64 = 2.0;

impl AdvancedAi {
    /// Greedy Zone-of-Control set-cover for `Front` slots around an enemy city
    /// without siege immunity. Returns `None` when off, frozen, or fewer than 2
    /// passable ring-1 candidates are available (falling back to stock slots).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn siege_encirclement_front_slots(
        &self,
        g: &Game,
        pid: usize,
        target: Pos,
        anchor: Pos,
        group_units: &[u32],
        pool: &BTreeSet<Pos>,
        on_post: impl Fn(Pos) -> bool,
        n_front: usize,
    ) -> Option<Vec<Pos>> {
        if !self.siege_encirclement_blocks_city_healing
            || !self.plays_planning_rules()
            || n_front < 2
        {
            return None;
        }
        let cid = g.city_at(target)?;
        let city = g.cities.get(&cid)?;
        if city.owner == pid || !g.is_at_war(pid, city.owner) {
            return None;
        }
        if g.governor_effect(city.owner, cid, crate::name!("city_siege_immunity")) > 0.0 {
            return None;
        }

        let passable_ring: Vec<Pos> = g
            .nbrs(target)
            .into_iter()
            .filter(|pos| g.map.get(*pos).is_some_and(|t| g.rules.is_passable(t)))
            .collect();
        if passable_ring.len() < 2 {
            return None;
        }

        let candidates: Vec<Pos> = pool
            .iter()
            .copied()
            .filter(|tile| g.wdist(*tile, target) == 1 && on_post(*tile))
            .collect();
        if candidates.len() < 2 {
            return None;
        }

        // Seed coverage with friendly military units outside this group that
        // already occupy or project ZOC onto ring tiles.
        let mut covered: BTreeSet<Pos> = BTreeSet::new();
        for unit in g.units.values() {
            if unit.owner != pid
                || group_units.contains(&unit.id)
                || g.rules.units[unit.kind].class != "military"
                || g.wdist(unit.pos, target) > 2
            {
                continue;
            }
            if passable_ring.contains(&unit.pos) {
                covered.insert(unit.pos);
            }
            if g.exerts_zoc(unit) {
                for &ring_pos in &passable_ring {
                    if g.wdist(unit.pos, ring_pos) == 1 && !g.map.has_river_edge(unit.pos, ring_pos)
                    {
                        covered.insert(ring_pos);
                    }
                }
            }
        }

        let tile_covers = |tile: Pos| -> Vec<Pos> {
            passable_ring
                .iter()
                .copied()
                .filter(|&ring_pos| {
                    ring_pos == tile
                        || (g.wdist(tile, ring_pos) == 1 && !g.map.has_river_edge(tile, ring_pos))
                })
                .collect()
        };

        let mut remaining = candidates;
        let mut chosen = Vec::with_capacity(n_front.min(remaining.len()));
        for _ in 0..n_front {
            if remaining.is_empty() {
                break;
            }
            let mut scored: Vec<(usize, f64, i32, Pos)> = remaining
                .iter()
                .copied()
                .map(|tile| {
                    let newly_covered = tile_covers(tile)
                        .into_iter()
                        .filter(|p| !covered.contains(p))
                        .count();
                    let mut defense = g.tile_defense_bonus(tile);
                    if g.map.has_river_edge(tile, target) {
                        defense += ENCIRCLEMENT_RIVER_BONUS;
                    }
                    (newly_covered, defense, g.wdist(tile, anchor), tile)
                })
                .collect();
            scored.sort_by_shared(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| b.1.total_cmp(&a.1))
                    .then_with(|| a.2.cmp(&b.2))
                    .then_with(|| a.3.cmp(&b.3))
            });
            let best = scored[0].3;
            for pos in tile_covers(best) {
                covered.insert(pos);
            }
            chosen.push(best);
            remaining.retain(|&p| p != best);
        }

        (chosen.len() >= 2).then_some(chosen)
    }
}

#[cfg(test)]
mod tests;
