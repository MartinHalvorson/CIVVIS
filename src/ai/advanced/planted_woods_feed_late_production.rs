//! `planted-woods-feed-late-production`: after Conservation (or Medieval
//! Faires for Vietnam) and late Lumber Mill scaling, route multi-charge
//! Builders to plant Woods on barren flat tiles around Spaceport, Industrial,
//! and large core cities so subsequent charges build high-Production Lumber
//! Mills.
//!
//! `Action::Improve` with `"plant_woods"` is implemented in the rules engine
//! and live bridge (`Game::builder_operations`), yet previously only fired
//! inside `victory_conversion.rs` for Culture National Park preparation. A
//! flat barren plains, grassland, or tundra tile offers zero Production (and
//! flat tundra cannot even take a Farm), whereas planting Woods (+1
//! Production, +1 adjacent Appeal) followed by a Steel/Cybernetics Lumber
//! Mill yields +4 to +5 Production on the same tile — directly accelerating
//! Spaceports, Lasers, Wonders, and Carbon Recapture.
//!
//! With this opt-in gene on, once Lumber Mills are unlocked and either Steel
//! scaling is active (`lumber_mill_production >= 1.0`) or the empire holds a
//! Spaceport, a Builder with at least two remaining charges plants Woods on
//! the highest-value nearby barren flat tile (`wdist <= 3` of a qualifying
//! city, `wdist <= 6` of the Builder, no hills, no feature, no resource, no
//! existing improvement) before falling through to lower-yield flatland work.
//!
//! Off by default (`Kind::OptIn`); `AdvancedAi::legacy()` and frozen rival
//! chairs are unchanged.

use super::{civilian_safety, AdvancedAi};
use crate::game::{Action, Game};
use crate::Pos;

const PLANT_WOODS_MIN_CHARGES: i32 = 2;
const PLANT_WOODS_SCAN_RADIUS: i32 = 6;
const PLANT_WOODS_WORK_RADIUS: i32 = 3;
const PLANT_WOODS_CORE_POP: i32 = 10;

impl AdvancedAi {
    fn city_wants_planted_woods(g: &Game, city: &crate::game::City) -> i32 {
        let mut score = 0;
        if g.city_has_district_family(city, crate::name!("spaceport")) {
            score += 20;
        }
        if g.city_has_district_family(city, crate::name!("industrial_zone")) {
            score += 10;
        }
        if city.pop >= PLANT_WOODS_CORE_POP {
            score += 4;
        }
        score
    }

    pub(super) fn best_planted_woods_target(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        if !self.planted_woods_feed_late_production
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid || unit.kind != "builder" || unit.charges < PLANT_WOODS_MIN_CHARGES {
            return None;
        }
        if !g.players[pid].techs.contains(&crate::name!("machinery")) {
            return None;
        }
        let has_spaceport = g.cities.values().any(|city| {
            city.owner == pid && g.city_has_district_family(city, crate::name!("spaceport"))
        });
        if !has_spaceport && g.tree_effect(pid, "lumber_mill_production") < 1.0 {
            return None;
        }
        let from = unit.pos;
        let reach = self
            .builder_reach_safety_on()
            .then(|| self.builder_reach(g, pid, from, civilian_safety::REACH_SCAN_RADIUS));

        let mut best: Option<(i32, Pos)> = None;
        for city in g.cities.values().filter(|city| city.owner == pid) {
            let city_bonus = Self::city_wants_planted_woods(g, city);
            if city_bonus <= 0 {
                continue;
            }
            for &pos in &city.owned_tiles {
                if pos == city.pos
                    || g.wdist(city.pos, pos) > PLANT_WOODS_WORK_RADIUS
                    || g.wdist(from, pos) > PLANT_WOODS_SCAN_RADIUS
                {
                    continue;
                }
                if self.builder_targets.iter().any(|(other, target)| {
                    *other != uid && *target == pos && g.units.contains_key(other)
                }) {
                    continue;
                }
                if let Some(ref reach_map) = reach {
                    if pos != from && !self.builder_job_out_of_reach(g, pid, uid, pos, reach_map) {
                        continue;
                    }
                }
                let tile = &g.map.tiles[&pos];
                if tile.hills
                    || tile.feature.is_some()
                    || tile.resource.is_some()
                    || tile.improvement.is_some()
                    || tile.flooded
                    || tile.district.is_some()
                    || tile.district_foundation.is_some()
                    || tile.wonder.is_some()
                {
                    continue;
                }
                if !g
                    .builder_operations(pid, pos)
                    .iter()
                    .any(|op| op == "plant_woods")
                {
                    continue;
                }
                let tundra_bonus = if tile.terrain == "tundra" { 6 } else { 0 };
                let score = city_bonus + tundra_bonus - g.wdist(from, pos) * 2;
                if best.is_none_or(|(old, bp)| score > old || (score == old && pos < bp)) {
                    best = Some((score, pos));
                }
            }
        }
        best.map(|(_, pos)| pos)
    }

    pub(super) fn planted_woods_builder_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        let target = self.best_planted_woods_target(g, pid, uid)?;
        let from = g.units.get(&uid)?.pos;
        if target == from {
            let applied = g
                .apply(
                    pid,
                    &Action::Improve {
                        unit: uid,
                        improvement: crate::name!("plant_woods"),
                    },
                )
                .is_ok();
            if applied {
                self.builder_targets.remove(&uid);
                return Some(true);
            }
            return None;
        }
        let stepped = if self.builder_reach_safety_on() {
            self.builder_step_out_of_reach(g, pid, uid, target)
        } else {
            self.builder_step_toward_barbarian_safe(g, pid, uid, target)
        };
        if stepped {
            self.builder_targets.insert(uid, target);
            return Some(true);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::VictoryTarget;
    use super::*;
    use crate::game::Game;

    fn woods_board() -> (Game, u32, Pos, u32) {
        let mut g = Game::new_full(2, 24, 16, 2831, 200, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let center = g.units[&s0].pos;
        let cid = g.found_city_for(0, center, None);
        let pad_pos = g
            .nbrs(center)
            .into_iter()
            .find(|n| !g.rules.is_water(&g.map.tiles[n]))
            .unwrap();
        let flat_pos = g
            .nbrs(center)
            .into_iter()
            .find(|n| *n != pad_pos && !g.rules.is_water(&g.map.tiles[n]))
            .unwrap();
        {
            let tile = g.map.tiles.get_mut(&flat_pos).unwrap();
            tile.terrain = crate::name!("plains");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.flooded = false;
            tile.district = None;
            tile.district_foundation = None;
            tile.wonder = None;
        }
        {
            let city = g.cities.get_mut(&cid).unwrap();
            city.districts.insert(crate::name!("spaceport"), pad_pos);
            if !city.owned_tiles.contains(&flat_pos) {
                city.owned_tiles.push(flat_pos);
            }
        }
        g.players[0].techs.insert(crate::name!("machinery"));
        g.players[0].techs.insert(crate::name!("steel"));
        g.players[0].civics.insert(crate::name!("conservation"));
        let uid = g.spawn_unit("builder", 0, flat_pos);
        g.units.get_mut(&uid).unwrap().charges = 3;
        g.board_written();
        (g, cid, flat_pos, uid)
    }

    #[test]
    fn planted_woods_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("planted-woods-feed-late-production", |ai| {
            ai.planted_woods_feed_late_production
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.planted_woods_feed_late_production);
    }

    #[test]
    fn builder_plants_woods_on_barren_flat_tile_in_spaceport_city() {
        let (mut g, _, flat_pos, uid) = woods_board();
        let mut off = AdvancedAi::targeting(VictoryTarget::Science);
        assert_eq!(off.planted_woods_builder_step(&mut g, 0, uid), None);
        assert_eq!(g.map.tiles[&flat_pos].feature, None);

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_planted_woods_feed_late_production();
        assert_eq!(on.planted_woods_builder_step(&mut g, 0, uid), Some(true));
        assert_eq!(g.map.tiles[&flat_pos].feature, Some(crate::name!("forest")));
    }

    #[test]
    fn skips_single_charge_builder_and_hills() {
        let (mut g, _, flat_pos, uid) = woods_board();
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_planted_woods_feed_late_production();

        g.units.get_mut(&uid).unwrap().charges = 1;
        assert_eq!(on.best_planted_woods_target(&g, 0, uid), None);

        g.units.get_mut(&uid).unwrap().charges = 3;
        g.map.tiles.get_mut(&flat_pos).unwrap().hills = true;
        assert_ne!(on.best_planted_woods_target(&g, 0, uid), Some(flat_pos));
    }
}
