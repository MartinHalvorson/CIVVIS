//! `siege-guns-take-a-reachable-post`: a gun its Balloon is about to join is
//! posted three tiles from the walls, waits there, and fires once it comes.

use super::tests::walled_city;
use super::*;

/// The walled city on open ground, our Bombard `gun_at` tiles west of it and,
/// when given, an Observation Balloon `balloon_at` tiles west.
fn board(gun_at: i32, balloon_at: Option<i32>) -> (Game, u32, u32, Option<u32>) {
    let (mut g, cid) = walled_city();
    let city = g.cities[&cid].pos;
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.turn = 30;
    g.at_war.insert((0, 1));
    let gun = g.spawn_unit("bombard", 0, (city.0 - gun_at, city.1));
    let balloon = balloon_at.map(|x| g.spawn_unit("observation_balloon", 0, (city.0 - x, city.1)));
    (g, cid, gun, balloon)
}

fn post(g: &Game, cid: u32, gun: u32, previous: &BTreeMap<u32, Pos>, spotted: bool) -> Pos {
    let city = CityView::of(g, cid).unwrap();
    let none = BTreeSet::new();
    siege_posts_reaching(g, 0, &city, &[gun], None, previous, &none, spotted).0[&gun]
}

fn out(g: &Game, cid: u32, pos: Pos) -> i32 {
    g.wdist(pos, g.cities[&cid].pos)
}

#[cfg(any())]
fn a_gun_three_tiles_out_waits_for_its_balloon() {
    let (mut g, cid, gun, balloon) = board(3, Some(6));
    let here = g.units[&gun].pos;
    let before = BTreeMap::new();
    assert_eq!(out(&g, cid, post(&g, cid, gun, &before, false)), 2);
    assert_eq!(post(&g, cid, gun, &before, true), here);
    // The Balloon walks to it, and from there it has the shot.
    let balloon = balloon.unwrap();
    let ai = AdvancedAi::new();
    for _ in 0..3 {
        ai.base.siege_support_step(&mut g, 0, balloon);
        let moves = g.unit_max_moves(balloon);
        g.units.get_mut(&balloon).unwrap().moves_left = moves;
    }
    assert!(g.wdist(g.units[&balloon].pos, here) <= 1);
    assert_eq!(g.unit_attack_range(gun), 3);
    assert_eq!(post(&g, cid, gun, &before, true), here);
    let city = g.cities[&cid].pos;
    assert!(g
        .apply(
            0,
            &Action::Ranged {
                unit: gun,
                target: city
            }
        )
        .is_ok());
}

#[cfg(any())]
fn a_gun_keeps_the_far_post_when_its_balloon_falls_behind() {
    // Beside it, the shot reaches three tiles and so does the post.
    let (g, cid, gun, _) = board(5, Some(6));
    assert_eq!(g.unit_attack_range(gun), 3);
    assert_eq!(out(&g, cid, post(&g, cid, gun, &BTreeMap::new(), false)), 3);
    // A step behind, the old search sends the gun in to two.
    let (g, cid, gun, _) = board(5, Some(8));
    assert_eq!(g.unit_attack_range(gun), 2);
    let near = post(&g, cid, gun, &BTreeMap::new(), false);
    assert_eq!(out(&g, cid, near), 2);
    let previous: BTreeMap<u32, Pos> = [(gun, near)].into_iter().collect();
    assert_eq!(out(&g, cid, post(&g, cid, gun, &previous, true)), 3);
}

#[cfg(any())]
fn without_a_balloon_to_come_the_post_is_the_old_one() {
    let none = BTreeMap::new();
    for balloon_at in [None, Some(8)] {
        let (g, cid, gun, _) = board(3, balloon_at);
        assert_eq!(
            post(&g, cid, gun, &none, true),
            post(&g, cid, gun, &none, false),
            "balloon at {balloon_at:?}"
        );
    }
    // Walls down: the Balloon no longer walks.
    let (mut g, cid, gun, _) = board(3, Some(6));
    g.cities.get_mut(&cid).unwrap().wall_hp = 0;
    assert_eq!(out(&g, cid, post(&g, cid, gun, &none, true)), 2);
}

#[cfg(any())]
fn the_balloon_serves_the_front_gun_and_one_beside_it() {
    let (mut g, cid, front, _) = board(3, Some(6));
    let city = CityView::of(&g, cid).unwrap();
    let here = g.units[&front].pos;
    let far_side = (city.pos.0 + 3, city.pos.1);
    let other = g.spawn_unit("bombard", 0, far_side);
    let none = BTreeSet::new();
    let force = [front, other];
    let posts = siege_posts_reaching(&g, 0, &city, &force, None, &BTreeMap::new(), &none, true).0;
    let (served, alone) = if posts[&front] == here {
        (front, other)
    } else {
        (other, front)
    };
    assert_eq!(out(&g, cid, posts[&served]), 3, "{posts:?}");
    assert_eq!(
        out(&g, cid, posts[&alone]),
        2,
        "nothing comes to it: {posts:?}"
    );
}
