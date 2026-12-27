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
