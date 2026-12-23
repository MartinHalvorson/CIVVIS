use super::*;
use std::sync::Arc;

const HOME: Pos = (10, 10);
const FRONT: Pos = (14, 10);

fn raided_city() -> (Game, BasicAi, usize, u32) {
    let mut g = Game::new_full(2, 32, 20, 90_318, 120, 0, true);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    g.barb_camp_guards.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.hills = false;
    }
    g.current = 0;
    g.place_city(0, HOME, None);
    let barb = g.barb_pid.unwrap();
    let raider = g.spawn_test_unit("warrior", barb, (12, 10));
    let mut ai = BasicAi::new();
    ai.barbarian_tactics = true;
    (g, ai, barb, raider)
}

#[test]
fn a_garrison_arrives_and_holds_until_the_raider_leaves() {
    let (mut g, mut ai, barb, raider) = raided_city();
    let uid = g.spawn_test_unit("warrior", 0, (9, 10));
    assert_eq!(
        ai.barbarian_garrison_step(&mut g, 0, uid, &[barb]),
        Some(true)
    );
    assert_eq!(g.units[&uid].pos, HOME);
    assert!(g.units[&uid].moves_left > 0.0);
    assert_eq!(ai.garrison_assignments(&g, 0, &[barb]), [(uid, HOME)]);
    assert_eq!(ai.barbarian_response_objective(&g, 0, uid, &[barb]), None);
    assert!(!ai.military_step(&mut g, 0, uid));
    assert!(g.units[&uid].fortified);
    // A fresh allowance on an already fortified body used to send it out
    // after fortify_or_stop returned false.
    g.units.get_mut(&uid).unwrap().moves_left = 2.0;
    assert!(!ai.military_step(&mut g, 0, uid));
    assert_eq!(g.units[&uid].pos, HOME);
    g.remove_unit(raider);
    assert_eq!(ai.barbarian_garrison_step(&mut g, 0, uid, &[barb]), None);
}

#[test]
fn a_garrison_can_still_shoot_before_its_hold() {
    let (mut g, mut ai, _, raider) = raided_city();
    let archer = g.spawn_test_unit("archer", 0, HOME);
    g.units.get_mut(&raider).unwrap().hp = 1;
    assert!(ai.military_step(&mut g, 0, archer));
    assert!(!g.units.contains_key(&raider));
    assert_eq!(g.units[&archer].pos, HOME);
}

#[test]
fn an_occupied_city_neither_displaces_recovery_nor_calls_an_extra_guard() {
    let (mut g, mut ai, barb, raider) = raided_city();
    let uid = g.spawn_test_unit("warrior", 0, HOME);
    g.spawn_test_unit("warrior", 0, (9, 10));
    ai.recovering_units.insert(uid);
    assert!(ai.garrison_assignments(&g, 0, &[barb]).is_empty());
    ai.recovering_units.clear();
    let settler = g.spawn_test_unit("settler", 0, HOME);
    g.units.get_mut(&uid).unwrap().linked_to = Some(settler);
    assert!(ai.garrison_assignments(&g, 0, &[barb]).is_empty());
    g.units.get_mut(&uid).unwrap().linked_to = None;
    g.barb_camp_guards.insert((12, 10), raider);
    assert!(ai.garrison_assignments(&g, 0, &[barb]).is_empty());
}

#[test]
fn an_observed_camp_sentry_does_not_pin_a_defender_but_a_nearby_raider_does() {
    let (mut g, ai, barb, guard) = raided_city();
    let uid = g.spawn_test_unit("warrior", 0, HOME);
    let camp = g.units[&guard].pos;
    g.barb_camps.insert(camp, g.turn);
    g.barb_camp_guards.insert(camp, guard);
    let view = g.player_decision_view(0);
    assert!(view.units.contains_key(&guard));
    assert!(view.barb_camps.contains_key(&camp));
    assert!(view.barb_camp_guards.is_empty());
    assert!(ai.garrison_assignments(&view, 0, &[barb]).is_empty());

    g.spawn_test_unit("warrior", barb, (11, 10));
    let view = g.player_decision_view(0);
    assert_eq!(ai.garrison_assignments(&view, 0, &[barb]), [(uid, HOME)]);
}

#[test]
fn the_bounded_garrison_goes_to_the_more_damaged_city_at_equal_pressure() {
    let (mut g, ai, barb, _) = raided_city();
    let cid = g.place_city(0, FRONT, None);
    g.cities.get_mut(&cid).unwrap().hp = 100;
    let uid = g.spawn_test_unit("warrior", 0, (14, 9));
    let other = g.spawn_test_unit("warrior", 0, (9, 10));
    assert_eq!(ai.garrison_assignments(&g, 0, &[barb]), [(uid, FRONT)]);
    g.relocate(other, HOME);
    g.spawn_test_unit("warrior", barb, (8, 10));
    assert_eq!(ai.garrison_assignments(&g, 0, &[barb]), [(other, HOME)]);
    assert!(ai.garrison_assignments(&g, 0, &[1]).is_empty());
}

/// Classify every plot from the rules, without the neutral shortcut or
/// either of the precomputed sets of places a hostile can reach.
fn check_healing_targets(g: &Game, pid: usize, envelopes: Arc<AttackEnvelopes>) {
    let _memo = g.query_memo();
    let mut expected_cities = crate::fast_map::FastSet::default();
    let mut expected_friendly = crate::fast_map::FastSet::default();
    let mut expected_neutral = crate::fast_map::FastSet::default();
    let sources = BasicAi::district_strike_sources(g, pid);
    let friendly = |cid| {
        g.cities
            .get(&cid)
            .is_some_and(|city| city.owner == pid || g.suzerain_of(city.owner) == Some(pid))
    };
    for &pos in g.map.tiles.keys() {
        let Some(tile) = g.map.get(pos) else { continue };
        let city = g.city_at(pos);
        let sheltered = city.is_some() || g.defending_district_at(pos).is_some();
        let exposed = envelopes.iter().any(|(_, reach)| reach.contains(&pos))
            || sources
                .iter()
                .any(|&source| g.wdist(source, pos) <= 2 && g.line_of_sight_from(source, pos));
        if exposed && !sheltered {
            continue;
        }
        let rate = g.healing_location(pid, pos).rate();
        if tile.owner_city.is_some_and(friendly) {
            if rate >= 15 {
                if city.is_some_and(friendly) {
                    expected_cities.insert(pos);
                } else {
                    expected_friendly.insert(pos);
                }
            }
        } else if rate == 10 {
            expected_neutral.insert(pos);
        }
    }
    let ai = BasicAi::new();
    let targets = ai.safe_healing_targets(g, pid, &envelopes);
    assert_eq!(targets.cities, expected_cities);
    assert_eq!(targets.friendly_tiles, expected_friendly);
    assert!(targets.neutral_tiles.get().is_none());
    let covered = ai.covered_tiles(&envelopes);
    assert_eq!(
        *targets.neutral_tiles_for(g, pid, &covered),
        expected_neutral
    );
    assert_eq!(BasicAi::healing_cities(g, pid), expected_cities);
    assert!(g.indexed_city_positions().eq(g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|&pos| g.city_at(pos).is_some())
        .map(Some)));
}

#[test]
fn city_routes_skip_the_other_healing_sites_only_when_the_first_search_succeeds() {
    for seed in 91_485..=91_487 {
        let mut g = Game::new_full(3, 24, 16, seed, 120, 1, false);
        let centre = g
            .units
            .values()
            .find(|u| u.owner == 0 && u.kind == "settler")
            .unwrap()
            .pos;
        g.place_city(0, centre, None);
        for uid in g.player_unit_ids(0) {
            g.remove_unit(uid);
        }
        let uid = g.spawn_unit("warrior", 0, centre);
        let nearby = g
            .nbrs(centre)
            .into_iter()
            .find(|pos| g.can_move(uid, *pos))
            .expect("a legal first step from the capital");
        // Hostile coverage reaches the city, which still shelters a unit.
        let reach = EnvelopeReach::from_tiles(vec![centre]);
        let envelopes = Arc::new(vec![(1, Arc::new(reach))]);
        for inside in [true, false] {
            if !inside {
                g.relocate(uid, nearby);
            }
            for board in [&g, &g.player_decision_view(0)] {
                let helper = BasicAi::new();
                let targets = helper.safe_healing_targets(board, 0, &envelopes);
                assert!(targets.cities.contains(&centre));
                let first = board.route_step_to_any(uid, &targets.cities);
                assert_eq!(first, (!inside).then_some(centre));
                let covered = helper.covered_tiles(&envelopes);
                let expected = first
                    .or_else(|| board.route_step_to_any(uid, &targets.friendly_tiles))
                    .or_else(|| {
                        board.route_step_to_any(uid, targets.neutral_tiles_for(board, 0, &covered))
                    })
                    .filter(|next| board.can_move(uid, *next));
                let ai = BasicAi::new();
                assert_eq!(ai.safe_healing_step(board, 0, uid, &envelopes), expected);
                assert_eq!(
                    ai.safe_healing_targets_cache.lock().is_none(),
                    first.is_some()
                );
            }
        }
        // Swapping tile coordinates preserves the set of map keys but
        // leaves the city in a different slot from its position.
        g.map.tiles.get_mut(&centre).unwrap().pos = nearby;
        g.map.tiles.get_mut(&nearby).unwrap().pos = centre;
        assert!(g.indexed_city_positions().any(|p| p.is_none()));
        let targets = BasicAi::new().safe_healing_targets(&g, 0, &envelopes);
        assert!(targets.cities.contains(&centre));
        assert_eq!(BasicAi::healing_cities(&g, 0), targets.cities);
    }
}

#[test]
fn healing_targets_match_the_rules_on_complete_and_observed_maps() {
    for seed in 91_485..=91_487 {
        let mut g = Game::new_full(3, 24, 16, seed, 120, 1, false);
        for pid in 0..3 {
            let start = g
                .units
                .values()
                .find(|u| u.owner == pid && u.kind == "settler")
                .unwrap()
                .pos;
            let cid = g.place_city(pid, start, None);
            g.cities.get_mut(&cid).unwrap().wall_hp = 100;
        }
        g.at_war.insert((0, 1));
        let minor = g
            .players
            .iter()
            .find(|p| p.is_minor && !p.is_barbarian && !p.is_free_city)
            .unwrap()
            .id;
        g.players[0].envoys = vec![(minor, 6)];
        assert_eq!(g.suzerain_of(minor), Some(0));
        for pid in 0..3 {
            let view = g.player_decision_view(pid);
            assert!(view
                .map
                .tiles
                .values()
                .any(|tile| view.rules.is_unknown(tile)));
            for board in [&g, &view] {
                let envelopes = BasicAi::new().enemy_attack_envelopes(board, pid);
                check_healing_targets(board, pid, envelopes);
            }
        }
    }
}

#[test]
fn healing_targets_distinguish_unclaimed_plots_from_districts_and_city_centres() {
    let mut g = Game::new_full(2, 20, 14, 91_488, 120, 0, false);
    let start = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .unwrap()
        .pos;
    g.place_city(0, start, None);
    g.map.tiles.get_mut(&start).unwrap().owner_city = None;
    let empty: Vec<_> = g
        .map
        .tiles
        .values()
        .filter(|t| t.owner_city.is_none() && t.pos != start)
        .map(|t| t.pos)
        .take(3)
        .collect();
    g.map.tiles.get_mut(&empty[0]).unwrap().district = Some(crate::name!("campus"));
    g.map.tiles.get_mut(&empty[2]).unwrap().owner_city = Some(u32::MAX);
    let reach = EnvelopeReach::from_tiles(vec![empty[1]]);
    check_healing_targets(&g, 0, Arc::new(vec![(1, Arc::new(reach))]));
}
