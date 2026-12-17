//! Keep the last healthy local shooter in range of a native duel's home front.
//!
//! Amanitore at turn 35 in native Deity T9 `civvis-t9-20261203T170539Z`
//! sent its only Slinger one hex farther from unwalled Qasr Ibrim for a
//! Stage siege. Gaul's visible Archer was four hexes from the city and
//! hit it next turn. The near city had not yet tripped the ordinary
//! Defend assignment. Keep safe Stage endpoints no farther from that city
//! when there is no other healthy shooter near it. This is a geometric
//! warning, not a claim that the Archer has a legal shot or can capture.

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

    #[test]
    fn only_local_healthy_shooter_keeps_cover_when_visible_enemy_is_on_the_approach() {
        let (g, home, shooter, _) = duel();
        let screen =
            for_shooter(&g, 0, shooter).expect("known archer four hexes from an open city");
        assert_eq!(screen.center, g.cities[&home].pos);
        assert!(screen.keeps_cover(&g, g.units[&shooter].pos));
        assert!(screen.keeps_cover(&g, (14, 10)));
        assert!(!screen.keeps_cover(&g, (11, 11)));
    }

    #[test]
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

    #[test]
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

    #[test]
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
