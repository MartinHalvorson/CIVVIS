use super::*;
use std::sync::Arc;

#[test]
fn visible_raiders_still_have_the_home_pursuit_limit_with_camps_off() {
    let mut g = Game::new_full(2, 24, 16, 14_233, 80, 0, true);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("plains");
    }
    let home = (4, 7);
    let far = (14, 7);
    g.place_city(0, home, None);
    let guard = g.spawn_test_unit("warrior", 0, (5, 7));
    let scout = g.spawn_test_unit("scout", 0, (14, 6));
    let barb = g.barb_pid.take().unwrap();
    g.players[barb].alive = true;
    g.at_war.insert((0, barb));
    g.spawn_test_unit("warrior", barb, far);
    let ai = BasicAi::new();
    assert!(g.player_can_see(0, far));
    assert!(!BasicAi::raid_in_play(&g, 0, guard, barb));
    assert!(BasicAi::raid_in_play(&g, 0, scout, barb));
    assert_eq!(ai.nearest_enemy(&g, 0, guard, &[barb]), None);
    // A major at the same distance remains a campaign target.
    let other = (14, 8);
    g.at_war.insert((0, 1));
    g.spawn_test_unit("warrior", 1, other);
    assert_eq!(ai.nearest_enemy(&g, 0, guard, &[barb, 1]), Some(other));
    let near = (6, 7);
    g.spawn_test_unit("warrior", barb, near);
    assert!(BasicAi::raid_in_play(&g, 0, guard, barb));
    assert_eq!(ai.nearest_enemy(&g, 0, guard, &[barb, 1]), Some(near));
}

#[test]
fn an_unseen_builder_cannot_steer_a_later_ffa_patrol() {
    let mut g = Game::new_full(2, 24, 16, 14_233, 80, 0, false);
    g.duel_trades = Some(crate::game::DuelTrades::CplFfa);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for t in g.map.tiles.values_mut() {
        *t = crate::world::Tile::new(t.pos);
        t.terrain = crate::name!("plains");
    }
    let home = (6, 7);
    g.place_city(0, home, None);
    g.current = 0;
    let patrol = |mut world: Game, hidden: bool| {
        if hidden {
            world.spawn_test_unit("builder", 1, (17, 7));
            assert!(!world.player_can_see(0, (17, 7)));
        }
        let uid = world.spawn_test_unit("archer", 0, home);
        let mut view = world.player_decision_view(0);
        assert_eq!(scouting_index(&view, 0, uid), 0);
        assert!(view.player_unit_ids(1).is_empty());
        let mut ai = BasicAi::new();
        let posts = ai.build_patrol_posts(&view, 0, uid);
        assert!(posts.len() >= 2);
        assert!(ai.patrol_step(&mut view, 0, uid));
        assert_eq!(view.units[&uid].pos, posts[0]);
        (uid, view.units[&uid].pos)
    };
    let (first, a) = patrol(g.clone(), false);
    let (second, b) = patrol(g, true);
    assert_eq!(second, first + 1);
    assert_eq!(a, b);
}

#[test]
fn ffa_scouts_share_the_roster_and_other_profiles_keep_their_offsets() {
    use crate::game::DuelTrades;
    let mut g = Game::new_full(2, 24, 16, 32_883, 80, 0, false);
    let i = g.player_unit_ids(0).len();
    let a = g.spawn_test_unit("scout", 0, (8, 7));
    g.spawn_test_unit("archer", 1, (18, 7));
    let b = g.spawn_test_unit("scout", 0, (9, 7));
    for profile in [None, Some(DuelTrades::Ppl), Some(DuelTrades::RoyalRumble)] {
        g.duel_trades = profile;
        assert_eq!(scouting_index(&g, 0, b), b as usize);
    }
    g.duel_trades = Some(DuelTrades::CplFfa);
    assert_eq!(scouting_index(&g, 0, a), i);
    assert_eq!(scouting_index(&g, 0, b), i + 1);
    g.remove_unit(a);
    assert_eq!(scouting_index(&g, 0, b), i);
    Arc::make_mut(&mut g.host_observed).insert((8, 7));
    assert_eq!(scouting_index(&g, 0, b), b as usize);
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
        let minor = g.players.iter().find(|p| p.is_city_state()).unwrap().id;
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

/// A wounded Barbarian has no city to walk to. The shelter it finds among the
/// enemies near it is the one it would find knowing every enemy in the world,
/// on a flat map and on a globe.
#[test]
fn shelter_nearby_is_the_shelter_the_whole_world_would_give() {
    use crate::game::GameOptions;
    use crate::setup::{MapSize, MapTopology};
    for map_topology in [MapTopology::Flat, MapTopology::Planet] {
        let (width, height) = MapSize::for_players(3).dimensions(map_topology);
        let seed = crate::rng::fixture_seed("SHELTER", 77_052);
        let mut g = Game::new_with(GameOptions {
            map_topology,
            ..GameOptions::new(3, width, height, seed, 120, 0)
        });
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        let barbarian = g.players.iter().find(|p| p.is_barbarian).unwrap().id;
        let land: Vec<Pos> = g
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| !g.rules.is_water(tile) && g.rules.is_passable(tile))
            .map(|(pos, _)| *pos)
            .collect();
        for (index, pos) in land.iter().enumerate() {
            if index % 83 == 5 {
                let city = g.place_city(index / 83 % 3, *pos, None);
                g.cities.get_mut(&city).unwrap().wall_hp = 100;
            } else if index % 29 == 0 {
                let kind = ["warrior", "archer", "horseman"][index / 29 % 3];
                g.spawn_test_unit(kind, index / 29 % 3, *pos);
            }
        }
        let (mut stepped, mut nearby) = (0, 0);
        for pos in land.iter().skip(3).step_by(11) {
            if g.city_at(*pos).is_some() || !g.unit_ids_at(*pos).is_empty() {
                continue;
            }
            let uid = g.spawn_test_unit("warrior", barbarian, *pos);
            g.units.get_mut(&uid).unwrap().hp = 30;
            let world = BasicAi::new().enemy_attack_envelopes(&g, barbarian);
            let expected = BasicAi::new().safe_healing_step(&g, barbarian, uid, &world);
            let (near, step) = BasicAi::new().safe_healing_step_with_local_envelopes(
                &g,
                barbarian,
                uid,
                *pos,
                &[],
            );
            assert_eq!(step, expected, "{map_topology:?} at {pos:?}");
            if let Some(step) = step {
                let strikers = |table: &AttackEnvelopes| -> Vec<u32> {
                    let mut ids: Vec<u32> = BasicAi::attackers_at(step, table).collect();
                    ids.sort_unstable();
                    ids
                };
                assert_eq!(strikers(&near), strikers(&world));
                stepped += 1;
            }
            nearby += usize::from(near.len() < world.len());
            g.remove_unit(uid);
        }
        assert!(stepped > 10, "{map_topology:?}: {stepped} units moved");
        assert!(nearby > 10, "{map_topology:?}: {nearby} left enemies out");
    }
}

/// A road can begin with a step the unit takes today or waits a night for, and not when every
/// tile beside it is refused.
#[test]
fn a_patrol_looks_for_roads_only_while_some_first_step_will_do() {
    let mut g = Game::new_full(2, 24, 16, 14_233, 80, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.wonder = None;
        tile.cliff_edges = [false; 6];
    }
    g.current = 0;
    let here = (8, 7);
    let uid = g.spawn_test_unit("archer", 0, here);
    let mut ai = BasicAi::new();
    assert!(ai.some_first_step_will_do(&g, uid));
    // One blow would destroy it on every tile beside it.
    let mut deadly: Vec<Pos> = g.nbrs(here).to_vec();
    ai.gun_lethal_tiles
        .insert(uid, deadly.iter().map(|&pos| (pos, 200.0)).collect());
    assert!(!ai.some_first_step_will_do(&g, uid));
    assert!(!ai.patrol_step(&mut g, 0, uid));
    assert_eq!(g.units[&uid].pos, here);
    // All but one, and that one costs more than the unit has left: it can wait for it.
    let open = deadly.pop().unwrap();
    ai.gun_lethal_tiles
        .insert(uid, deadly.iter().map(|&pos| (pos, 200.0)).collect());
    assert!(ai.some_first_step_will_do(&g, uid));
    g.map.tiles.get_mut(&open).unwrap().hills = true;
    g.units.get_mut(&uid).unwrap().moves_left = 1.0;
    assert!(!g.can_move(uid, open));
    assert!(ai.some_first_step_will_do(&g, uid));
}

/// A city-state's guard two tiles out is past its border, where no upgrade is
/// offered. It comes home for one, pays the minimum bill out of a purse a major
/// would hold back, and then stands guard again. A Free City never upgrades, so
/// its guard stays where it is.
#[test]
fn a_city_states_guard_comes_home_to_upgrade() {
    let mut g = Game::new_full(2, 24, 16, 14_233, 80, 0, true);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("plains");
    }
    let (home, post) = ((6, 7), (8, 7));
    g.place_city(1, home, None);
    g.players[1].is_minor = true;
    g.players[1].techs.insert(crate::name!("iron_working"));
    g.players[1].strategic_resources.clear();
    g.players[1].gold = 20.0;
    g.current = 1;
    let guard = g.spawn_test_unit("warrior", 1, post);
    assert_eq!(g.wdist(home, post), 2);
    assert!(g.map.tiles[&post].owner_city.is_none());

    let mut ai = BasicAi::new();
    ai.minor = true;
    let mut free = g.clone();
    free.players[1].is_barbarian = true;
    free.players[1].is_free_city = true;
    ai.peacetime_step(&mut free, 1, guard, false);
    assert_eq!(free.units[&guard].pos, post);

    assert!(ai.peacetime_step(&mut g, 1, guard, false));
    let now = g.units[&guard].pos;
    assert!(g.map.tiles[&now].owner_city.is_some(), "it came home");

    let unit = g.units.get_mut(&guard).unwrap();
    (unit.moves_left, unit.acted, unit.moved) = (2.0, false, false);
    BasicAi::upgrade_units(&mut g, 1);
    assert_eq!(g.units[&guard].kind, "swordsman");
    assert_eq!(g.players[1].gold, 5.0, "the minimum bill, 15 Gold");
}
