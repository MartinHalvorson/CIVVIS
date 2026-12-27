//! `raided-city-builds-its-walls`: an unwalled city of ours that barbarians
//! have struck starts its Walls ahead of routine production.
//!
//! Tourney 8, 11-29 (named in 4 of 40 reviewed Lv 8 games as "lost to
//! loyalty"): Moscow (civvis-t7-20261129T011813Z) fell at t94 at Loyalty 100
//! rising +20 a turn, so it did not flip. Barbarians took it: a Line Infantry
//! of player 63 struck it on t90-t93. Barbarians had already struck the city
//! seven times on t40-t57 (Warriors, a Spearman, Crossbowmen). It had Masonry
//! from t40 and 5-8 Production, and Walls cost 40 there. Its queue still ran
//! warrior, archer, spearman, then theater, amphitheater, lavra, shrine,
//! skirmisher, and it started Walls only at t91, three turns before it fell.
//! Sinope (065338Z) fell the same way, to barbarian Swordsmen at 58 of 200
//! health with no wall.
//!
//! Every wall claim skips the barbarian seat. The capital and frontier genes
//! watch a peaceful major, and `walls-for-the-war-front` needs a war with a
//! major. The baseline barbarian defence (`BasicAi::barbarian_defense_item`)
//! reaches its wall loop only once the city's defence gap is zero, and an
//! outmatched army never closes that gap.
//!
//! A strike here means a frame where the city is below full health and a
//! visible barbarian land soldier stands within [`RAID_TILES`]. Live city ids
//! change between frames, so strikes are keyed by the city's tile. A strike
//! lasts [`RAID_STANDARD`] Standard turns. Once invested, the wall finishes
//! even after that window. A head that finishes this turn, or a land soldier
//! within [`RAID_DEFENDER_TURNS`] of done, keeps the queue. The head that is
//! displaced keeps its progress. The defence handoffs that run after this
//! claim still have the last word.

use super::*;

const RAID_TILES: i32 = 2;
#[allow(non_snake_case)]
#[inline(always)]
fn RAID_STANDARD() -> u32 { crate::ai::knobs::u(1334, 30) }
#[allow(non_snake_case)]
#[inline(always)]
fn RAID_DEFENDER_TURNS() -> f64 { crate::ai::knobs::f(1313, 2.0) }

impl AdvancedAi {
    fn raided_city_unwalled(g: &Game, pid: usize, cid: u32) -> bool {
        g.cities
            .get(&cid)
            .is_some_and(|city| city.owner == pid && g.city_max_wall_hp(city) <= 0)
    }

    fn raiding_barbarian(g: &Game, unit: &crate::game::Unit) -> bool {
        let spec = &g.rules.units[unit.kind];
        g.players
            .get(unit.owner)
            .is_some_and(|owner| owner.is_barbarian)
            && spec.class == "military"
            && spec.domain.as_deref().is_none_or(|domain| domain == "land")
            && (spec.is_melee_capable() || spec.has_ranged_attack())
    }

    /// A land soldier in training: one nearly done keeps the queue.
    fn raided_city_defender(g: &Game, item: &Item) -> bool {
        matches!(item, Item::Unit { unit } if g.rules.units.get(unit).is_some_and(|spec| {
            spec.class == "military"
                && spec.domain.as_deref().is_none_or(|domain| domain == "land")
                && (spec.is_melee_capable() || spec.has_ranged_attack())
        }))
    }

    /// Record this frame's barbarian strikes on our unwalled cities. No-op
    /// with the gene off.
    #[cfg(test)]
    pub(super) fn remember_raided_cities(&mut self, g: &Game, pid: usize) {
        let mut visible = None;
        self.remember_raided_cities_with_vision(g, pid, &mut visible);
    }

    pub(super) fn remember_raided_cities_with_vision(
        &mut self,
        g: &Game,
        pid: usize,
        visible: &mut Option<std::sync::Arc<TileBits>>,
    ) {
        if !self.raided_city_builds_its_walls {
            return;
        }
        let window = g.standard_duration(RAID_STANDARD());
        self.raided_city_strikes
            .retain(|_, struck| *struck <= g.turn && g.turn - *struck <= window);
        let damaged: Vec<Pos> = g
            .cities
            .values()
            .filter(|city| {
                city.owner == pid
                    && city.hp < CITY_MAX_HP()
                    && Self::raided_city_unwalled(g, pid, city.id)
            })
            .map(|city| city.pos)
            .collect();
        if damaged.is_empty() {
            return;
        }
        for unit in g.units.values() {
            if !Self::raiding_barbarian(g, unit) {
                continue;
            }
            if !damaged
                .iter()
                .any(|&at| g.wdist(at, unit.pos) <= RAID_TILES)
            {
                continue;
            }
            let visible_ref = visible.get_or_insert_with(|| g.player_vision_frame(pid));
            if !g.sees(visible_ref, unit.pos) || !g.unit_visible_to(unit.id, pid) {
                continue;
            }
            for &at in &damaged {
                if g.wdist(at, unit.pos) <= RAID_TILES {
                    self.raided_city_strikes.insert(at, g.turn);
                }
            }
        }
    }

    /// The turn barbarians last struck this unwalled city, within the window.
    /// `None` with the gene off.
    pub(super) fn raided_city_struck_on(&self, g: &Game, pid: usize, cid: u32) -> Option<u32> {
        if !self.raided_city_builds_its_walls || !Self::raided_city_unwalled(g, pid, cid) {
            return None;
        }
        let window = g.standard_duration(RAID_STANDARD());
        self.raided_city_strikes
            .get(&g.cities[&cid].pos)
            .copied()
            .filter(|struck| *struck <= g.turn && g.turn - *struck <= window)
    }

    pub(super) fn claim_raided_city_walls(&self, g: &mut Game, pid: usize) {
        if !self.raided_city_builds_its_walls {
            return;
        }
        let walls = Item::Building {
            building: crate::name!("walls"),
        };
        for cid in g.player_city_ids(pid) {
            if !Self::raided_city_unwalled(g, pid, cid) || !g.can_produce(pid, cid, &walls) {
                continue;
            }
            let struck = self.raided_city_struck_on(g, pid, cid);
            if struck.is_none() && g.item_invested_production(cid, &walls) <= 0.0 {
                continue;
            }
            let head = g.cities[&cid].queue.first().cloned();
            if head.as_ref() == Some(&walls) {
                continue;
            }
            let production = g.city_yields(cid).production.max(0.1);
            if let Some(item) = &head {
                let remaining = g.item_remaining_cost_for_city(pid, cid, item);
                let turns = g
                    .host_production_turns(cid, item)
                    .filter(|turns| turns.is_finite() && *turns > 0.0)
                    .unwrap_or(remaining / production);
                if remaining <= production + f64::EPSILON
                    || (Self::raided_city_defender(g, item) && turns <= RAID_DEFENDER_TURNS())
                {
                    continue;
                }
            }
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: walls.clone(),
                },
            )
            .is_err()
            {
                continue;
            }
            let turns = g
                .host_production_turns(cid, &walls)
                .filter(|turns| turns.is_finite() && *turns > 0.0)
                .unwrap_or_else(|| g.item_remaining_cost_for_city(pid, cid, &walls) / production);
            let why = struck.map_or_else(
                || "the walls already invested finish".to_string(),
                |turn| format!("barbarians struck it on t{turn} and it has no wall"),
            );
            think!(self.journal(), Military, Decision,
                "{} builds its walls against the raiders", g.cities[&cid].name;
                "raided-city-builds-its-walls: {why}; {turns:.1} turns{}",
                head.map_or(String::new(), |item| format!(
                    "; {} keeps its progress", Self::plain_item(&item))));
        }
    }
}

#[cfg(test)]
mod tests;
