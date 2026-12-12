use super::*;
use std::sync::Arc;

/// Classify every plot from the rules, without the neutral shortcut or
/// either of the precomputed sets of places a hostile can reach.
fn check_healing_targets(g: &Game, pid: usize, envelopes: Arc<AttackEnvelopes>) {
    let _memo = g.query_memo();
    let mut expected = SafeHealingTargets {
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
    let targets = BasicAi::new().safe_healing_targets(g, pid, &envelopes);
    assert_eq!(*targets, expected);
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

#[test]
fn only_an_unthreatened_garrison_without_a_retreat_can_skip_the_attack_map() {
    let mut board = Game::new_full(2, 20, 14, 91_489, 120, 0, false);
    let start = board
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .unwrap()
        .pos;
    for uid in board.units.keys().copied().collect::<Vec<_>>() {
        board.remove_unit(uid);
    }
    let cid = board.place_city(0, start, None);
    let fort = board.nbrs(start)[0];
    let tile = board.map.tiles.get_mut(&fort).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.feature = None;
    tile.owner_city = Some(cid);
    tile.district = Some(crate::name!("encampment"));
    board
        .cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("encampment"), fort);
    assert_eq!(board.defending_district_at(fort), Some(cid));

    for case in [
        "city",
        "fort",
        "fallout",
        "remembered",
        "pillaged",
        "approximate",
    ] {
        let mut g = board.clone();
        let pos = if matches!(case, "fort" | "pillaged") {
            fort
        } else {
            start
        };
        let uid = g.spawn_test_unit("warrior", 0, pos);
        g.units.get_mut(&uid).unwrap().hp = 5;
        let mut ai = BasicAi::new();
        match case {
            "fallout" => {
                g.map.tiles.get_mut(&pos).unwrap().fallout_until = g.turn + 5;
                assert!(BasicAi::movement_hazard_damage(&g, 0, pos) > 5.0);
            }
            "remembered" => {
                let mut memories = ai.unit_memories.borrow_mut();
                let memory = memories.entry(uid).or_default();
                memory.retreat_until = Some(g.turn + 2);
                memory.danger = Some(UnitDangerMemory {
                    position: pos,
                    expected_damage: 50,
                    observed_turn: g.turn,
                    expires_turn: g.turn + 3,
                });
            }
            "pillaged" => {
                g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
                assert_eq!(g.defending_district_at(pos), None);
            }
            "approximate" => ai.envelope_cache_across_own_moves = true,
            _ => {}
        }
        let result = ai.retreat_step(&mut g, 0, uid);
        let skipped = ai.attack_envelope_cache.lock().unwrap().is_none();
        assert_eq!(skipped, matches!(case, "city" | "fort"), "{case}");
        if skipped {
            let envelopes = ai.enemy_attack_envelopes(&g, 0);
            assert_eq!(
                BasicAi::evacuation_incoming_damage(&g, 0, uid, pos, &envelopes),
                0.0
            );
            assert_eq!(result, None);
        }
    }
}
