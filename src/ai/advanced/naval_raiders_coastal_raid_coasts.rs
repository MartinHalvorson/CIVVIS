//! `naval-raiders-coastal-raid-coasts`: actively execute `Action::CoastalRaid`
//! with Naval Raiders (Privateers, Submarines, Nuclear Submarines, U-Boats,
//! Sea Dogs) and `knarr`-enabled Naval Melee ships (Norway Longships/melee)
//! against visible coastal Barbarian Camps, Spaceports, Districts, and enemy
//! improvements.
//!
//! Why: Both the simulator engine (`Game::do_coastal_raid`) and the live
//! Civ VI bridge (`COASTAL_RAID` in `civvis_orders.rs`) implement coastal
//! raiding, yet `AdvancedAi` never emits `Action::CoastalRaid` (only
//! `barbarians.rs` calls it). Coastal raids generate huge instant Science,
//! Culture, Gold, and Faith spoils, heal wounded raiders by +50 HP on coastal
//! Farms/Plantations/Pastures/Holy Sites, clear coastal Barbarian Camps, and
//! cripple enemy coastal Districts/Spaceports while leaving fast raiders
//! movement points to slip away.

use super::*;
use crate::shared_sort::SharedSort;

fn unit_can_coastal_raid(g: &Game, pid: usize, unit: &crate::game::Unit) -> bool {
    let spec = &g.rules.units[unit.kind];
    spec.promotion_class == "naval_raider"
        || (spec.promotion_class == "naval_melee" && g.has_ability(pid, "knarr"))
}

fn coastal_raid_target_score(
    g: &Game,
    pid: usize,
    unit_hp: i32,
    target: Pos,
    visible: &TileBits,
) -> Option<f64> {
    if !g.sees(visible, target) {
        return None;
    }
    let tile = g.map.get(target)?;
    if g.rules.is_water(tile) || !g.pillageable_at(pid, target) {
        return None;
    }
    if tile.improvement.as_deref() == Some("barbarian_camp") {
        return Some(250.0);
    }
    let wounded = unit_hp <= 70;
    if let Some(imp) = tile.improvement {
        let mut score = match imp.as_str() {
            "farm" | "plantation" | "pasture" | "camp" => {
                if wounded {
                    230.0
                } else {
                    105.0
                }
            }
            "mine" | "quarry" | "lumber_mill" | "oil_well" => 125.0,
            _ => 95.0,
        };
        if tile
            .resource
            .and_then(|res| g.rules.resources.get(res))
            .is_some_and(|spec| matches!(spec.class.as_str(), "strategic" | "luxury"))
        {
            score += 35.0;
        }
        return Some(score);
    }
    if let Some(district) = tile.district {
        let mut score = if g.district_is_family(district, crate::name!("spaceport")) {
            360.0
        } else if g.district_is_family(district, crate::name!("holy_site")) && wounded {
            245.0
        } else if g.district_is_family(district, crate::name!("campus"))
            || g.district_is_family(district, crate::name!("theater"))
            || g.district_is_family(district, crate::name!("industrial_zone"))
            || g.district_is_family(district, crate::name!("commercial_hub"))
            || g.district_is_family(district, crate::name!("harbor"))
            || g.district_is_family(district, crate::name!("aerodrome"))
        {
            195.0
        } else {
            150.0
        };
        if let Some(city) = tile.owner_city.and_then(|cid| g.cities.get(&cid)) {
            let unpillaged_buildings = city
                .buildings
                .iter()
                .filter(|b| {
                    !city.pillaged_buildings.contains(*b)
                        && g.rules.buildings[*b]
                            .district
                            .is_some_and(|fam| g.district_is_family(district, fam))
                })
                .count();
            if unpillaged_buildings > 0 {
                score += 40.0;
            }
        }
        return Some(score);
    }
    None
}

fn best_adjacent_raid(
    g: &Game,
    pid: usize,
    pos: Pos,
    unit_hp: i32,
    visible: &TileBits,
) -> Option<(Pos, f64)> {
    let mut best: Option<(Pos, f64)> = None;
    for target in g.nbrs(pos) {
        let Some(score) = coastal_raid_target_score(g, pid, unit_hp, target, visible) else {
            continue;
        };
        if best.is_none_or(|(old_pos, old_score)| {
            score > old_score || (score == old_score && target < old_pos)
        }) {
            best = Some((target, score));
        }
    }
    best
}

fn step_is_safe_for_raider(g: &Game, pid: usize, uid: u32, step: Pos, visible: &TileBits) -> bool {
    let unit = &g.units[&uid];
    let own_str = g.unit_strength(unit, false);
    !g.units.values().any(|enemy| {
        enemy.owner != pid
            && g.is_at_war(pid, enemy.owner)
            && g.sees(visible, enemy.pos)
            && g.unit_visible_to(enemy.id, pid)
            && g.wdist(step, enemy.pos) <= 1
            && g.rules.units[enemy.kind].class == "military"
            && g.unit_strength(enemy, false) > own_str * 1.15
    })
}

impl AdvancedAi {
    /// Execute high-value coastal raids (`Action::CoastalRaid`) with eligible
    /// Naval Raiders and `knarr` Naval Melee ships before ordinary movement
    /// sails them past undefended coastal pillage targets. Exact no-op while
    /// `naval_raiders_coastal_raid_coasts` is off.
    pub(super) fn coastal_raid_with_naval_raiders(&mut self, g: &mut Game, pid: usize) -> usize {
        if !self.naval_raiders_coastal_raid_coasts || !self.plays_planning_rules() {
            return 0;
        }
        let mut raiders: Vec<u32> = g
            .units
            .values()
            .filter(|u| {
                u.owner == pid && !u.acted && u.moves_left > 0.0 && unit_can_coastal_raid(g, pid, u)
            })
            .map(|u| u.id)
            .collect();
        if raiders.is_empty() {
            return 0;
        }
        raiders.sort_by_shared(|a, b| a.cmp(b));

        let visible = self.battlefront_visibility(g, pid);
        let mut raids = 0usize;
        for uid in raiders {
            let Some(unit) = g.units.get(&uid).cloned() else {
                continue;
            };
            if unit.acted || unit.moves_left <= 0.0 {
                continue;
            }
            if let Some((target, _)) = best_adjacent_raid(g, pid, unit.pos, unit.hp, &visible) {
                let raided = g
                    .apply(pid, &Action::CoastalRaid { unit: uid, target })
                    .is_ok();
                if raided {
                    raids += 1;
                    continue;
                }
            }
            // If no adjacent target yet and the ship has enough movement to
            // close 1 safe water hex and raid on the same turn, take it.
            if unit.moves_left < 2.0 {
                continue;
            }
            let mut best_step: Option<(Pos, Pos, f64)> = None;
            for step in g.nbrs(unit.pos) {
                if !g.can_move(uid, step)
                    || !g.map.get(step).is_some_and(|t| g.rules.is_water(t))
                    || !step_is_safe_for_raider(g, pid, uid, step, &visible)
                {
                    continue;
                }
                let Some((target, score)) = best_adjacent_raid(g, pid, step, unit.hp, &visible)
                else {
                    continue;
                };
                if best_step.is_none_or(|(old_step, old_target, old_score)| {
                    score > old_score
                        || (score == old_score && (step, target) < (old_step, old_target))
                }) {
                    best_step = Some((step, target, score));
                }
            }
            let Some((step, target, _)) = best_step else {
                continue;
            };
            if g.apply(
                pid,
                &Action::Move {
                    unit: uid,
                    to: step,
                },
            )
            .is_ok()
                && g.units
                    .get(&uid)
                    .is_some_and(|u| !u.acted && u.moves_left > 0.0)
                && g.apply(pid, &Action::CoastalRaid { unit: uid, target })
                    .is_ok()
            {
                raids += 1;
            }
        }
        raids
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coastal_raid_fixture() -> (Game, Pos, u32) {
        let mut g = Game::new_full(2, 24, 16, 42_937, 200, 0, false);
        g.turn = 110;
        let enemy_cap = g.player_city_ids(1)[0];
        let enemy_pos = g.cities[&enemy_cap].pos;
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();

        let ring1: Vec<Pos> = g.nbrs(enemy_pos).into_iter().collect();
        let target_pos = ring1[0];
        let water_pos = g
            .nbrs(target_pos)
            .into_iter()
            .find(|&p| p != enemy_pos && g.wdist(p, enemy_pos) == 2)
            .expect("adjacent coastal tile outside city center");

        if let Some(tile) = g.map.tiles.get_mut(&target_pos) {
            tile.terrain = crate::name!("grassland");
            tile.hills = true;
            tile.feature = None;
            tile.owner_city = Some(enemy_cap);
            tile.improvement = Some(crate::name!("mine"));
            tile.pillaged = false;
            tile.district = None;
        }
        if let Some(tile) = g.map.tiles.get_mut(&water_pos) {
            tile.terrain = crate::name!("coast");
            tile.hills = false;
            tile.feature = None;
            tile.owner_city = None;
            tile.improvement = None;
            tile.district = None;
        }
        let stale: Vec<u32> = g
            .units
            .values()
            .filter(|u| u.pos == water_pos || u.pos == target_pos)
            .map(|u| u.id)
            .collect();
        for id in stale {
            g.remove_unit(id);
        }
        let privateer = g.spawn_test_unit("privateer", 0, water_pos);
        g.board_written();
        (g, target_pos, privateer)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().naval_raiders_coastal_raid_coasts);
        assert!(!AdvancedAi::legacy().naval_raiders_coastal_raid_coasts);
        let mut ai = AdvancedAi::new();
        ai.enable_naval_raiders_coastal_raid_coasts();
        assert!(ai.naval_raiders_coastal_raid_coasts);
        ai.disable_naval_raiders_coastal_raid_coasts();
        assert!(!ai.naval_raiders_coastal_raid_coasts);
    }

    #[test]
    fn privateer_coastal_raids_adjacent_enemy_mine_for_spoils() {
        let (mut g_off, target_pos, _privateer) = coastal_raid_fixture();
        let mut g_on = g_off.clone();
        let gold_before = g_on.players[0].gold;

        let mut off = AdvancedAi::targeting(VictoryTarget::Domination);
        assert_eq!(off.coastal_raid_with_naval_raiders(&mut g_off, 0), 0);
        assert!(!g_off.map.tiles[&target_pos].pillaged);

        let mut on = AdvancedAi::targeting(VictoryTarget::Domination);
        on.enable_naval_raiders_coastal_raid_coasts();
        assert_eq!(
            on.coastal_raid_with_naval_raiders(&mut g_on, 0),
            1,
            "on: Privateer executes CoastalRaid against enemy coastal Mine"
        );
        assert!(
            g_on.map.tiles[&target_pos].pillaged,
            "enemy coastal Mine is pillaged"
        );
        assert!(
            g_on.players[0].gold > gold_before,
            "raider earned coastal pillage Gold spoils ({:.0} -> {:.0})",
            gold_before,
            g_on.players[0].gold
        );
    }
}
