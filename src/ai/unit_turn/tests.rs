use super::*;
use std::sync::Arc;

struct AllHealingPlots {
    cities: crate::fast_map::FastSet<Pos>,
    friendly_tiles: crate::fast_map::FastSet<Pos>,
    neutral_tiles: crate::fast_map::FastSet<Pos>,
}

/// Classify every plot from the rules, without the neutral shortcut or
/// either of the precomputed sets of places a hostile can reach.
fn all_healing_plots(g: &Game, pid: usize, envelopes: &AttackEnvelopes) -> AllHealingPlots {
    let _memo = g.query_memo();
    let mut expected = AllHealingPlots {
        cities: Default::default(),
        friendly_tiles: Default::default(),
        neutral_tiles: Default::default(),
    };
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
                    expected.cities.insert(pos);
                } else {
                    expected.friendly_tiles.insert(pos);
                }
            }
        } else if rate == 10 {
            expected.neutral_tiles.insert(pos);
        }
    }
    expected
}

fn check_healing_targets(g: &Game, pid: usize, envelopes: Arc<AttackEnvelopes>) {
    let _memo = g.query_memo();
    let ai = BasicAi::new();
    let expected = all_healing_plots(g, pid, &envelopes);
    let targets = ai.safe_healing_targets(g, pid, &envelopes);
    for &pos in g.map.tiles.keys() {
        for (priority, plots) in [
            (HealingPriority::Friendly, &expected.friendly_tiles),
            (HealingPriority::Neutral, &expected.neutral_tiles),
        ] {
            assert_eq!(
                BasicAi::safe_healing_plot(g, pid, &targets, priority, pos),
                plots.contains(&pos),
                "seat {pid} at {pos:?}"
            );
        }
    }
    for uid in g.player_unit_ids(pid) {
        let step = g
            .route_step_to_any(uid, &expected.cities)
            .or_else(|| g.route_step_to_any(uid, &expected.friendly_tiles))
            .or_else(|| g.route_step_to_any(uid, &expected.neutral_tiles))
            .filter(|pos| g.can_move(uid, *pos));
        assert_eq!(ai.safe_healing_step(g, pid, uid, &envelopes), step);
    }
    assert_eq!(BasicAi::healing_cities(g, pid), expected.cities);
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
                let targets = all_healing_plots(board, 0, &envelopes);
                assert!(targets.cities.contains(&centre));
                let first = board.route_step_to_any(uid, &targets.cities);
                assert_eq!(first, (!inside).then_some(centre));
                let expected = first
                    .or_else(|| board.route_step_to_any(uid, &targets.friendly_tiles))
                    .or_else(|| board.route_step_to_any(uid, &targets.neutral_tiles))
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
        let targets = all_healing_plots(&g, 0, &envelopes);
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
