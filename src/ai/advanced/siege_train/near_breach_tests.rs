//! `guns-post-for-a-near-breach`: the fit guns of a walled siege whose shots
//! open the walls within `NEAR_BREACH_TURNS` enter their firing posts on a
//! survivable reply. Over the 10-04/05 control runs, 537 walled Invest/Reduce
//! siege-turns had such guns within seven tiles and 58% saw no shot on the
//! city: the guns held one tile outside their own range.

use super::tests::{at_distance, walled_city};
use super::*;

/// `walled_city` on open grassland, at war, its walls at full strength.
fn open_walled_city() -> (Game, u32) {
    let (mut g, cid) = walled_city();
    let city = g.cities[&cid].pos;
    for tile in g.map.tiles.values_mut() {
        if tile.pos != city {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
        }
    }
    g.map_script = crate::setup::MapScript::Pangaea;
    g.turn = 30;
    g.at_war.insert((0, 1));
    assert!(g.cities[&cid].wall_hp > 0, "fixture: walls stand");
    (g, cid)
}

/// A firing post two tiles out and a start three tiles out beside it.
fn lane(g: &Game, cid: u32) -> (Pos, Pos) {
    let city = g.cities[&cid].pos;
    at_distance(g, cid, 2)
        .into_iter()
        .find_map(|post| {
            g.nbrs(post)
                .into_iter()
                .find(|start| g.wdist(*start, city) == 3)
                .map(|start| (start, post))
        })
        .expect("a start beside a post")
}

/// The live seat's siege defaults, with or without the gene.
fn train(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_siege_train();
    ai.enable_shared_danger();
    if gene {}
    ai
}

fn siege(ai: &mut AdvancedAi, cid: u32, stage: SiegeStage, posts: &[(u32, Pos)]) {
    ai.sieges.insert(
        cid,
        Siege {
            stage,
            taker: None,
            entered: 25,
            assessed: 29,
            posts: posts.iter().copied().collect(),
            short_since: None,
        },
    );
}

/// A catapult at the fitness floor: the city's strike on its post (~37)
/// leaves no 20-point margin, but the reply's upper roll (~44) still leaves
/// it standing.
const GUN_HP: i32 = 50;

fn lone_gun(g: &mut Game, cid: u32) -> (u32, Pos, Pos) {
    let (start, post) = lane(g, cid);
    let gun = g.spawn_unit("catapult", 0, start);
    g.units.get_mut(&gun).unwrap().hp = GUN_HP;
    (gun, start, post)
}

/// Walls low enough for the lone gun to open them within the window.
fn wear_walls_to(g: &mut Game, cid: u32, gun: u32, turns: f64) {
    let per_shot = wall_damage_per_shot(g, gun, cid);
    assert!(per_shot > 0.0, "fixture: the gun hurts the walls");
    g.cities.get_mut(&cid).unwrap().wall_hp = ((per_shot * turns).floor() as i32).max(1);
}

#[test]
fn a_lone_gun_enters_for_a_near_breach_only_under_the_gene() {
    for gene in [false, true] {
        let (mut g, cid) = open_walled_city();
        let (gun, start, post) = lone_gun(&mut g, cid);
        wear_walls_to(&mut g, cid, gun, 3.0);
        let mut ai = train(gene);
        siege(&mut ai, cid, SiegeStage::Invest, &[(gun, post)]);
        let reply = ai.approach_danger(&g, 0, post, gun);
        assert!(
            f64::from(GUN_HP) <= reply + ENTRY_HP_MARGIN
                && f64::from(GUN_HP) > reply * NEAR_BREACH_REPLY_ROLL,
            "fixture: the reply on the post reads {reply:.1}"
        );
        let city = CityView::of(&g, cid).unwrap();
        let moved = ai.post_step(&mut g, 0, gun, &city);
        if gene {
            assert_eq!(moved, Some(true), "the gun takes its post");
            assert_eq!(g.units[&gun].pos, post);
        } else {
            assert_eq!(moved, None, "the margin keeps it out");
            assert_eq!(g.units[&gun].pos, start);
        }
    }
}

/// Two posts two tiles out, each with a start three tiles out beside it, the
/// posts apart.
fn two_lanes(g: &Game, cid: u32) -> [(Pos, Pos); 2] {
    let city = g.cities[&cid].pos;
    let posts = at_distance(g, cid, 2);
    let lane = |post: Pos| {
        g.nbrs(post)
            .into_iter()
            .find(|start| g.wdist(*start, city) == 3)
            .map(|start| (start, post))
    };
    let first = lane(posts[0]).expect("a start beside the first post");
    let second = posts
        .iter()
        .copied()
        .filter(|post| g.wdist(*post, first.1) >= 3)
        .find_map(|post| lane(post).filter(|(start, _)| g.wdist(*start, first.0) >= 2))
        .expect("a second lane apart from the first");
    [first, second]
}
