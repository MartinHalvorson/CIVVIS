use super::*;

const KONGO: Pos = (10, 12);
const EGYPT: Pos = (16, 12);

/// Kongo, Egypt and Sumeria on flat grass with a city each and no units.
/// Egypt has founded Taoism and Sumeria Hinduism, with a Follower belief each.
fn board(leader: Option<&str>) -> (Game, [u32; 3]) {
    let mut g = Game::new_full(3, 60, 24, 77_310, 200, 0, false);
    for pid in 0..3 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let mut ids = [0; 3];
    for (pid, pos) in [KONGO, EGYPT, (40, 12)].into_iter().enumerate() {
        ids[pid] = g.place_city(pid, pos, None);
    }
    for (pid, civ) in ["Kongo", "Egypt", "Sumeria"].into_iter().enumerate() {
        g.players[pid].civ = civ.to_string();
    }
    for (pid, faith, belief) in [
        (1, "Taoism", "choral_music"),
        (2, "Hinduism", "feed_the_world"),
    ] {
        g.players[pid].religion = Some(faith.to_string());
        g.players[pid].religion_beliefs = vec![Name::new(belief)];
        follow(&mut g, ids[pid], faith);
    }
    if let Some(leader) = leader {
        Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
            .insert(0, leader.to_string());
    }
    (g, ids)
}

fn follow(g: &mut Game, city: u32, faith: &str) {
    let pressure = &mut g.cities.get_mut(&city).unwrap().pressure;
    pressure.clear();
    pressure.insert(faith.to_string(), 10_000.0);
}

/// An Apostle of `pid` adds `belief` to its religion.
fn evangelize(g: &mut Game, pid: usize, city: u32, belief: &str) {
    let apostle = g.spawn_unit("apostle", pid, g.cities[&city].pos);
    g.do_evangelize_belief(pid, apostle, belief).unwrap();
}

/// What a founder's beliefs pay Kongo in Faith.
fn paid(g: &Game) -> f64 {
    g.founder_belief_yields(0).faith
}

#[cfg(any())]
fn a_belief_taken_on_while_his_cities_follow_pays_mvemba_as_a_founder() {
    let (mut g, [kongo, egypt, _]) = board(None);
    follow(&mut g, kongo, "Taoism");
    assert_eq!(paid(&g), 0.0);
    evangelize(&mut g, 1, egypt, "pilgrimage");
    // 2 Faith for each of the two cities, to the founder and to him.
    assert_eq!(g.founder_belief_yields(1).faith, 4.0);
    assert_eq!(paid(&g), 4.0);

    // No majority, no pay; another religion's cities pay all the same.
    g.cities.get_mut(&kongo).unwrap().pressure.clear();
    assert_eq!(paid(&g), 0.0);
    follow(&mut g, kongo, "Hinduism");
    assert_eq!(paid(&g), 4.0);
    follow(&mut g, egypt, "Hinduism");
    assert_eq!(paid(&g), 6.0);
}

#[cfg(any())]
fn a_majority_that_comes_after_the_belief_pays_nothing() {
    let (mut g, [kongo, egypt, _]) = board(None);
    evangelize(&mut g, 1, egypt, "pilgrimage");
    follow(&mut g, kongo, "Taoism");
    assert_eq!(paid(&g), 0.0);
    // Nor does a belief of a religion his cities do not follow.
    let sumeria = g.player_city_ids(2)[0];
    evangelize(&mut g, 2, sumeria, "tithe");
    assert_eq!(g.founder_belief_yields(0), Yields::default());
}

#[cfg(any())]
fn only_mvemba_shares_a_belief() {
    let (mut g, [kongo, egypt, _]) = board(Some("LEADER_NZINGA_MBANDE"));
    follow(&mut g, kongo, "Taoism");
    evangelize(&mut g, 1, egypt, "pilgrimage");
    assert_eq!(paid(&g), 0.0);
    assert!(g.players[0].borrowed_beliefs.is_empty());
}

#[cfg(any())]
fn holy_order_stays_his_when_the_majority_is_gone() {
    let discount = crate::name!("religious_unit_faith_discount_pct");
    let (mut g, [kongo, egypt, _]) = board(None);
    follow(&mut g, kongo, "Taoism");
    assert_eq!(g.own_religion_effect(0, discount), 0.0);
    evangelize(&mut g, 1, egypt, "holy_order");
    assert_eq!(g.own_religion_effect(0, discount), 30.0);
    g.cities.get_mut(&kongo).unwrap().pressure.clear();
    assert_eq!(g.own_religion_effect(0, discount), 30.0);
}

#[cfg(any())]
fn a_soldier_is_asked_when_made_and_when_the_belief_comes() {
    let (mut g, [kongo, egypt, _]) = board(None);
    let beside = g.nbrs(KONGO)[0];
    let early = g.spawn_unit("warrior", 0, beside);
    let bonus = |g: &Game, uid: u32| g.religious_combat_belief_bonus(&g.units[&uid]);

    // The belief is there first: a soldier made before the majority never has
    // it, and one made after it does.
    evangelize(&mut g, 1, egypt, "defender_of_the_faith");
    follow(&mut g, kongo, "Taoism");
    let late = g.spawn_unit("warrior", 0, g.nbrs(KONGO)[1]);
    assert_eq!((bonus(&g, early), bonus(&g, late)), (0.0, 5.0));
    assert!(g.players[0].borrowed_beliefs.is_empty());
    let strength = g.unit_strength(&g.units[&late], false);
    assert_eq!(strength, g.unit_strength(&g.units[&early], false) + 5.0);

    // Not while his cities follow nothing.
    g.cities.get_mut(&kongo).unwrap().pressure.clear();
    assert_eq!(bonus(&g, late), 0.0);

    // The majority is there first: every soldier he has gets it.
    let (mut g, [kongo, egypt, _]) = board(None);
    let soldier = g.spawn_unit("warrior", 0, beside);
    follow(&mut g, kongo, "Taoism");
    evangelize(&mut g, 1, egypt, "just_war");
    assert_eq!(bonus(&g, soldier), 0.0);
    g.relocate(soldier, g.nbrs(EGYPT)[0]);
    assert_eq!(bonus(&g, soldier), 10.0);
}
