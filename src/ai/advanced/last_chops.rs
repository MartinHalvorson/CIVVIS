//! EXPERIMENT: the woods of the Spaceport cities go into the last ship and its stations.
//!
//! The best league players keep Builders for the end of the space race. Our seats reach
//! it with 24 Builder charges and 17 woods in their four Spaceport cities, and clear one
//! wood in two games (228 seats, 100 league maps): the woods stand under Lumber Mills,
//! and nothing is cleared under an improvement. Taking the mill off costs the Builder its
//! turn and no charge. A Forest then pays some 75 Production before the city's bonus,
//! where the last ship costs 1,050 and a laser station 300.
//!
//! The Moon and Mars get none of it: Mars waits for its technology in nine games of ten,
//! while a turn off the last ship is a turn off the landing.

use super::{Action, AdvancedAi, Game, Item, Pos};
use crate::name::Name;
use std::collections::BTreeSet;

/// How far a Builder comes for it, in tiles.
const REACH: i32 = 12;
/// How much further it goes for the woods of the city that launches than for another's.
const LAUNCH_CITY_LEAD: i32 = 4;
/// Tiles a wood that can be cleared now is worth over a mill to take off, and over a wait.
const MILL: i32 = 1;
const WAIT: i32 = 6;

impl AdvancedAi {
    fn last_chops_open(&self, g: &Game, pid: usize) -> bool {
        let player = &g.players[pid];
        player.counters.contains_key("exp_last_chops")
            && g.victory_conditions.science
            && player.techs.contains(&crate::name!("nanotechnology"))
            && player.science_projects.contains("launch_moon_landing")
            && self.science_endgame_lane_committed(g, pid)
    }

    /// The clearing that pays Production on `pos`, with or without a mill on it.
    fn wood_that_pays(g: &Game, pid: usize, pos: Pos) -> Option<&'static str> {
        let tile = g.map.get(pos)?;
        if tile.resource.is_some() || tile.wonder.is_some() || tile.district.is_some() {
            return None;
        }
        let operation = match tile.feature.as_deref()? {
            "forest" => "chop_woods",
            "jungle" => "chop_rainforest",
            _ => return None,
        };
        (g.builder_operation_payout(pid, pos, operation).iter())
            .any(|(paid, amount)| paid == "production" && *amount > 0.0)
            .then_some(operation)
    }

    /// Whether `cid` is at the last ship or a station, and short of more than a turn's work.
    fn takes_woods_now(g: &Game, pid: usize, cid: u32) -> bool {
        let head = g.cities[&cid].queue.first();
        let Some(item @ Item::Project { project }) = head else {
            return false;
        };
        match project.as_str() {
            "exoplanet_expedition" => {
                g.item_remaining_cost_for_city(pid, cid, item) > g.city_yields(cid).production
            }
            "lagrange_laser_station" | "terrestrial_laser_station" => true,
            _ => false,
        }
    }

    /// One Builder's turn on it. `None` where it has no part, so its other work goes on.
    pub(super) fn last_chops_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        if !self.last_chops_open(g, pid) || g.units.get(&uid)?.charges <= 0 {
            return None;
        }
        let from = g.units[&uid].pos;
        let player = &g.players[pid];
        let shipped = player.science_projects.contains("exoplanet_expedition");
        // From here on the last ship is only a matter of Production.
        let mills_go = shipped
            || (player.science_projects.contains("launch_mars_colony")
                && player.techs.contains(&crate::name!("smart_materials")));
        let pads: Vec<u32> = (g.player_city_ids(pid).into_iter())
            .filter(|cid| Self::city_has_spaceport(g, *cid))
            .collect();
        let at_the_ship = |cid: &u32| {
            matches!(g.cities[cid].queue.first(), Some(Item::Project { project })
                if *project == "exoplanet_expedition")
        };
        let launch = pads.iter().copied().find(at_the_ship).or_else(|| {
            (pads.iter().copied()).max_by(|a, b| {
                let made = |cid: &u32| g.city_yields(*cid).production;
                made(a).total_cmp(&made(b)).then(b.cmp(a))
            })
        });
        let taken: BTreeSet<Pos> = (self.builder_targets.iter())
            .filter(|(other, _)| **other != uid && g.units.contains_key(other))
            .map(|(_, pos)| *pos)
            .collect();
        let mut best: Option<(i32, Pos, &'static str, bool, bool)> = None;
        for &cid in &pads {
            let now = Self::takes_woods_now(g, pid, cid);
            let lead = if shipped || launch == Some(cid) {
                0
            } else {
                LAUNCH_CITY_LEAD
            };
            for &pos in &g.cities[&cid].owned_tiles {
                let away = g.wdist(from, pos);
                if away > REACH || taken.contains(&pos) {
                    continue;
                }
                let Some(operation) = Self::wood_that_pays(g, pid, pos) else {
                    continue;
                };
                let mill = g.map.tiles[&pos].improvement.is_some();
                let wait = match (mill, now, mills_go) {
                    (false, true, _) => 0,
                    (true, _, true) => MILL,
                    _ => WAIT,
                };
                let price = away + lead + wait;
                if best.is_none_or(|(least, at, ..)| (price, pos) < (least, at)) {
                    best = Some((price, pos, operation, mill, wait == WAIT));
                }
            }
        }
        let (_, pos, operation, mill, waits) = best?;
        self.builder_targets.insert(uid, pos);
        if pos != from {
            let stepped = if self.builder_reach_safety_on_for(g) {
                self.builder_step_out_of_reach(g, pid, uid, pos)
            } else {
                self.builder_step_toward_barbarian_safe(g, pid, uid, pos)
            };
            return stepped.then_some(true);
        }
        if waits {
            return Some(false);
        }
        let order = if mill {
            Action::RemoveImprovement { unit: uid }
        } else {
            Action::Improve {
                unit: uid,
                improvement: Name::new(operation),
            }
        };
        let done = g.apply(pid, &order).is_ok();
        if done && !g.units.contains_key(&uid) {
            self.builder_targets.remove(&uid);
        }
        // A refused order leaves the Builder to its other work.
        done.then_some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::VictoryTarget;

    #[test]
    fn a_builder_takes_the_mill_off_and_clears_the_wood_for_the_last_ship() {
        let mut g = Game::new_full(2, 24, 16, 43_252_000, 150, 0, false);
        for unit in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(unit);
        }
        g.map.clear_rivers();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        g.current = 0;
        let founder = g.spawn_test_unit("settler", 0, (5, 4));
        g.apply(0, &Action::FoundCity { unit: founder }).unwrap();
        let city = g.player_city_ids(0)[0];
        let wood = *(g.cities[&city].owned_tiles.iter())
            .find(|pos| **pos != (5, 4))
            .unwrap();
        let pad = *(g.cities[&city].owned_tiles.iter())
            .find(|pos| **pos != (5, 4) && **pos != wood)
            .unwrap();
        let spaceport = crate::name!("spaceport");
        g.map.tiles.get_mut(&pad).unwrap().district = Some(spaceport);
        let tile = g.map.tiles.get_mut(&wood).unwrap();
        tile.feature = Some(crate::name!("forest"));
        tile.improvement = Some(crate::name!("lumber_mill"));
        let ship = Item::Project {
            project: crate::name!("exoplanet_expedition"),
        };
        let held = g.cities.get_mut(&city).unwrap();
        held.districts.insert(spaceport, pad);
        held.queue = vec![ship];
        for tech in ["mining", "nanotechnology", "smart_materials"] {
            g.players[0].techs.insert(Name::new(tech));
        }
        for launched in ["earth_satellite", "moon_landing", "mars_colony"] {
            (g.players[0].science_projects).insert(format!("launch_{launched}"));
        }
        let builder = g.spawn_test_unit("builder", 0, wood);
        let charges = g.units[&builder].charges;
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        assert_eq!(ai.last_chops_step(&mut g, 0, builder), None);
        (g.players[0].counters).insert("exp_last_chops".to_string(), 1);
        assert_eq!(ai.last_chops_step(&mut g, 0, builder), Some(true));
        assert_eq!(g.map.tiles[&wood].improvement, None);
        assert!(g.map.tiles[&wood].feature.is_some());
        assert_eq!(g.units[&builder].charges, charges);
        let rested = g.units.get_mut(&builder).unwrap();
        rested.moves_left = 2.0;
        rested.acted = false;
        let before = g.cities[&city].production;
        assert_eq!(ai.last_chops_step(&mut g, 0, builder), Some(true));
        assert_eq!(g.map.tiles[&wood].feature, None);
        assert_eq!(g.units[&builder].charges, charges - 1);
        assert!(g.cities[&city].production >= before + 20.0);
        assert_eq!(ai.last_chops_step(&mut g, 0, builder), None);
    }
}
