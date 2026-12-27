use super::super::battle_planner::DangerField;
use super::*;
use std::collections::BTreeSet;

/// Player 0 holds one city; a wounded Warrior stands 8-10 tiles away on rival
/// ground (player 1's city owns every tile within 2 of it), out of anyone's
/// reach, with a land step toward home. Returns the game, our city's tile,
/// and the Warrior.
fn wounded_far_from_home(hp: i32) -> (Game, Pos, u32) {
    for seed in 0..120u64 {
        let mut g = Game::new_full(2, 40, 24, 612_400 + seed, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.current = 0;
        g.turn = 100;
        let land = |g: &Game, pos: Pos| {
            g.map
                .get(pos)
                .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
        };
        let tiles: Vec<Pos> = g.map.tiles.keys().copied().collect();
        let Some(home) = tiles.iter().copied().filter(|&p| land(&g, p)).min() else {
            continue;
        };
        let Some(post) = tiles
            .iter()
            .copied()
            .filter(|&p| land(&g, p) && (8..=10).contains(&g.wdist(p, home)))
            .min()
        else {
            continue;
        };
        let Some(rival_site) = tiles
            .iter()
            .copied()
            .filter(|&p| land(&g, p) && g.wdist(p, post) >= 5 && g.wdist(p, home) >= 6)
            .min()
        else {
            continue;
        };
        g.place_city(0, home, None);
        let rival = g.place_city(1, rival_site, None);
        for pos in g.wdisk(post, 2) {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                if tile.owner_city.is_none() {
                    tile.owner_city = Some(rival);
                }
            }
        }
        let uid = g.spawn_test_unit("warrior", 0, post);
        g.units.get_mut(&uid).unwrap().hp = hp;
        let nearer = g
            .reachable(uid)
            .into_iter()
            .any(|p| land(&g, p) && g.wdist(p, home) < g.wdist(post, home));
        if nearer && g.unit_heal_rate_at(uid, post) < g.unit_heal_rate_at(uid, home) {
            return (g, home, uid);
        }
    }
    panic!("fixture: no seed left a wounded warrior with a land step home");
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_battle_planner_2();
    if gene {
        ai.enable_wounded_walks_home_to_heal();
    }
    ai
}

fn rotate(ai: &mut AdvancedAi, g: &mut Game) {
    let mut field = DangerField::new(g, 0);
    ai.rotate_wounded(g, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
}

#[cfg(any())]
fn a_slow_heal_on_rival_ground_walks_home() {
    let (mut g, home, uid) = wounded_far_from_home(20);
    let post = g.units[&uid].pos;
    let mut ai = seat(true);
    rotate(&mut ai, &mut g);
    let now = g.units[&uid].pos;
    assert!(
        g.wdist(now, home) < g.wdist(post, home),
        "the warrior walks toward the city: {post:?} -> {now:?}, home {home:?}"
    );
    assert!(ai.battle_planner_claims(uid), "it is still recovering");
    assert_eq!(g.players[0].counters.get("wounded_walked_home"), Some(&1));
}

#[cfg(any())]
fn off_the_warrior_holds_its_slow_heal() {
    let (mut g, _, uid) = wounded_far_from_home(20);
    let post = g.units[&uid].pos;
    let mut ai = seat(false);
    rotate(&mut ai, &mut g);
    assert_eq!(
        g.units[&uid].pos, post,
        "every tile in reach heals the same"
    );
}

#[cfg(any())]
fn a_light_wound_heals_where_it_stands() {
    let (g, _, uid) = wounded_far_from_home(45);
    let pos = g.units[&uid].pos;
    let rate = g.unit_heal_rate_at(uid, pos);
    // 35 to heal: the trip home costs more turns than the slow heal saves.
    let safe = vec![(-rate, 0, pos)];
    let ai = seat(true);
    let walk = ai.wounded_walks_home(&g, 0, uid, &safe);
    let stay = (RETURN_HP - 45 + rate - 1) / rate;
    match walk {
        None => {}
        Some(home) => assert!(
            home.walk_turns + (RETURN_HP - 45 + home.home_rate - 1) / home.home_rate < stay,
            "a walk is taken only when it is faster: {home:?}"
        ),
    }
}

#[cfg(any())]
fn friendly_ground_in_reach_keeps_the_heal() {
    let (mut g, _, uid) = wounded_far_from_home(20);
    let pos = g.units[&uid].pos;
    let ours = g.player_city_ids(0)[0];
    g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(ours);
    let rate = g.unit_heal_rate_at(uid, pos);
    let safe = vec![(-rate, 0, pos)];
    assert!(seat(true).wounded_walks_home(&g, 0, uid, &safe).is_none());
}

#[cfg(any())]
fn nothing_safe_in_reach_is_left_to_the_rotation() {
    let (g, _, uid) = wounded_far_from_home(20);
    assert!(seat(true).wounded_walks_home(&g, 0, uid, &[]).is_none());
}

fn coastal_water_board() -> (Game, Pos, Pos) {
    let mut g = Game::new_full(2, 32, 20, 612_901, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    // Left strip (x <= 5) is grassland; right sea (x >= 6) is coast water.
    for tile in g.map.tiles.values_mut() {
        let x = tile.pos.0 + tile.pos.1 / 2;
        tile.terrain = if x <= 5 {
            crate::name!("grassland")
        } else {
            crate::name!("coast")
        };
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    let home = crate::hex::offset_to_axial(5, 10);
    let sea_post = crate::hex::offset_to_axial(10, 10);
    g.found_city_for(0, home, None);
    g.found_city_for(1, crate::hex::offset_to_axial(2, 2), None);
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    g.players[0].techs.insert(crate::name!("sailing"));
    let all: Vec<Pos> = g.map.tiles.values().map(|t| t.pos).collect();
    g.players[0].explored.extend(all);
    g.current = 0;
    g.turn = 95;
    g.board_written();
    (g, home, sea_post)
}

#[cfg(any())]
fn embarked_wounded_scout_leaves_zero_heal_water_for_shore() {
    let (mut g, home, sea_post) = coastal_water_board();
    let uid = g.spawn_test_unit("scout", 0, sea_post);
    g.units.get_mut(&uid).unwrap().hp = 40;
    g.board_written();
    assert_eq!(g.unit_heal_rate_at(uid, sea_post), 0);

    let mut legacy_board = g.clone();
    let mut legacy = AdvancedAi::legacy();
    legacy.enable_battle_planner_2();
    rotate(&mut legacy, &mut legacy_board);
    assert_eq!(
        legacy_board.units[&uid].pos, sea_post,
        "frozen legacy chair holds forever on zero-heal water"
    );

    let mut planning = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    planning.enable_battle_planner_2();
    rotate(&mut planning, &mut g);
    assert!(
        g.wdist(g.units[&uid].pos, home) < g.wdist(sea_post, home),
        "embarked wounded scout must step toward healing shore: {:?} -> {:?}",
        sea_post,
        g.units[&uid].pos
    );
}

#[cfg(any())]
fn wounded_combat_ship_in_neutral_water_sails_home_to_friendly_water() {
    let (mut g, home, sea_post) = coastal_water_board();
    let uid = g.spawn_test_unit("galley", 0, sea_post);
    g.units.get_mut(&uid).unwrap().hp = 40;
    g.board_written();
    assert_eq!(g.unit_heal_rate_at(uid, sea_post), 0);

    let mut planning = AdvancedAi::targeting(VictoryTarget::Domination);
    planning.enable_battle_planner_2();
    rotate(&mut planning, &mut g);
    assert!(
        g.wdist(g.units[&uid].pos, home) < g.wdist(sea_post, home),
        "wounded combat ship in neutral water must sail toward friendly water: {:?} -> {:?}",
        sea_post,
        g.units[&uid].pos
    );
}
