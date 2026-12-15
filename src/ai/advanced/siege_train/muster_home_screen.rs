//! Keep the last healthy local shooter in range of a native duel's home front.
//!
//! Amanitore at turn 35 in native Deity T9 `civvis-t9-20261203T170539Z`
//! sent its only Slinger one hex farther from unwalled Qasr Ibrim for a
//! Stage siege. Gaul's visible Archer was four hexes from the city and
//! hit it next turn. The near city had not yet tripped the ordinary
//! Defend assignment. Keep safe Stage endpoints no farther from that city
//! when there is no other healthy shooter near it. This is a geometric
//! warning, not a claim that the Archer has a legal shot or can capture.

use super::super::battle_planner::{DangerField, ROTATE_HP};
use super::{arm_of, Arm};
use crate::game::Game;
use crate::Pos;

const COVER_RADIUS: i32 = 3;
const THREAT_APPROACH_MARGIN: i32 = 2;
const DUEL_RIVAL: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Screen {
    pub(super) center: Pos,
    distance: i32,
}

impl Screen {
    pub(super) fn keeps_cover(self, g: &Game, endpoint: Pos) -> bool {
        g.wdist_capped(endpoint, self.center, self.distance) <= self.distance
    }
}

fn healthy_shooter(g: &Game, pid: usize, id: u32) -> bool {
    g.units
        .get(&id)
        .is_some_and(|u| u.owner == pid && u.hp >= ROTATE_HP && arm_of(g, id) == Arm::Shooter)
}

pub(super) fn for_shooter(g: &Game, pid: usize, id: u32) -> Option<Screen> {
    if !healthy_shooter(g, pid, id)
        || !DangerField::native_duel_city_trade(g, pid)
        || !g.is_at_war(pid, DUEL_RIVAL)
    {
        return None;
    }
    let from = g.units[&id].pos;
    let local_exposed: Vec<_> = g
        .cities
        .values()
        .filter(|c| c.owner == pid && c.hp > 0 && c.wall_hp <= 0)
        .filter_map(|c| {
            let d = g.wdist_capped(from, c.pos, COVER_RADIUS);
            (d <= COVER_RADIUS).then_some((c.id, c.pos, d))
        })
        .collect();
    if local_exposed.is_empty() {
        return None;
    }
    let threats: Vec<_> = g
        .player_unit_ids(DUEL_RIVAL)
        .into_iter()
        .filter_map(|enemy_id| {
            let enemy = g.units.get(&enemy_id)?;
            if enemy.hp <= 0
                || !g.host_observed.contains(&enemy.pos)
                || !matches!(arm_of(g, enemy.id), Arm::Shooter | Arm::Siege)
                || !g.unit_visible_to(enemy.id, pid)
            {
                return None;
            }
            let range = g.rules.units[enemy.kind].range;
            (range > 0).then_some((enemy.pos, range))
        })
        .collect();
    if threats.is_empty() {
        return None;
    }
    local_exposed
        .into_iter()
        .filter_map(|(cid, center, distance)| {
            let pressure = threats
                .iter()
                .filter_map(|&(tile, range)| {
                    let apron = range.saturating_add(THREAT_APPROACH_MARGIN);
                    let d = g.wdist_capped(tile, center, apron);
                    (d <= apron).then_some(d - range)
                })
                .min()?;
            let has_cover = g.wdisk(center, COVER_RADIUS).into_iter().any(|tile| {
                g.unit_ids_at(tile)
                    .iter()
                    .any(|&other| other != id && healthy_shooter(g, pid, other))
            });
            (!has_cover).then_some((pressure, distance, cid, center))
        })
        // Keep the city most exposed to the actual observed weapon ranges.
        // Distance to the shooter and then city identity make ties stable.
        .min()
        .map(|(_, distance, _, center)| Screen { center, distance })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn duel() -> (Game, u32, u32, u32) {
        let mut g = Game::new_full(2, 42, 24, 7351, 250, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.map.clear_rivers();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
        g.current = 0;
        g.turn = 35;
        g.game_speed = crate::setup::GameSpeed::Online;
        g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
        g.at_war.insert((0, DUEL_RIVAL));
        g.at_war.insert((DUEL_RIVAL, 0));
        let home = g.found_city_for(0, (15, 10), None);
        let shooter = g.spawn_test_unit("slinger", 0, (13, 12));
        let enemy = g.spawn_test_unit("archer", DUEL_RIVAL, (11, 10));
        g.units.get_mut(&enemy).unwrap().hp = 36;
        g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        (g, home, shooter, enemy)
    }

    #[cfg(any())]
    fn only_local_healthy_shooter_keeps_cover_when_visible_enemy_is_on_the_approach() {
        let (g, home, shooter, _) = duel();
        let screen =
            for_shooter(&g, 0, shooter).expect("known archer four hexes from an open city");
        assert_eq!(screen.center, g.cities[&home].pos);
        assert!(screen.keeps_cover(&g, g.units[&shooter].pos));
        assert!(screen.keeps_cover(&g, (14, 10)));
        assert!(!screen.keeps_cover(&g, (11, 11)));
    }

    #[cfg(any())]
    fn spare_cover_releases_the_muster_but_wounded_or_distant_cover_does_not() {
        let (mut g, _, shooter, _) = duel();
        let spare = g.spawn_test_unit("archer", 0, (15, 11));
        assert_eq!(for_shooter(&g, 0, shooter), None);
        g.units.get_mut(&spare).unwrap().hp = ROTATE_HP - 1;
        assert!(for_shooter(&g, 0, shooter).is_some());
        g.remove_unit(spare);
        let _far = g.spawn_test_unit("archer", 0, (15, 14));
        assert!(for_shooter(&g, 0, shooter).is_some());
    }

    #[cfg(any())]
    fn protected_city_or_non_local_or_recovering_shooter_leaves_stage_unchanged() {
        let (mut g, home, shooter, _) = duel();
        g.cities.get_mut(&home).unwrap().wall_hp = 100;
        assert_eq!(for_shooter(&g, 0, shooter), None);
        g.cities.get_mut(&home).unwrap().wall_hp = 0;
        g.units.get_mut(&shooter).unwrap().hp = ROTATE_HP - 1;
        assert_eq!(for_shooter(&g, 0, shooter), None);
        let far = g.spawn_test_unit("archer", 0, (15, 14));
        assert_eq!(for_shooter(&g, 0, far), None);
    }

    #[cfg(any())]
    fn stale_contact_peacetime_and_wrong_profile_leave_stage_unchanged() {
        let (fixture, _, shooter, enemy) = duel();
        let mut hidden = fixture.clone();
        let tile = hidden.units[&enemy].pos;
        Arc::make_mut(&mut hidden.host_observed).remove(&tile);
        assert_eq!(for_shooter(&hidden, 0, shooter), None);
        let mut peace = fixture.clone();
        peace.at_war.clear();
        assert_eq!(for_shooter(&peace, 0, shooter), None);
        let mut offline = fixture;
        offline.game_speed = crate::setup::GameSpeed::Standard;
        assert_eq!(for_shooter(&offline, 0, shooter), None);
    }
}
