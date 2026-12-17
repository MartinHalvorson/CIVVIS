//! `guns-enter-together`: fit siege guns of a walled siege step into the
//! city's strike ring together, sharing its once-a-turn blow. Live King
//! civvis-20261005T051413Z (game 102) held four fit Bombards three tiles
//! from walled Toronto from turn 137 to 145; not one fired in twenty turns.

use super::tests::{at_distance, plan_against, walled_city};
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

/// A siege train AI on the live seat's defaults for the danger reading.
fn train() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_siege_train();
    ai.enable_shared_danger();
    ai
}

/// The siege in Invest with each gun posted on its lane's post.
fn investing(ai: &mut AdvancedAi, cid: u32, posts: &[(u32, Pos)]) {
    ai.sieges.insert(
        cid,
        Siege {
            stage: SiegeStage::Invest,
            taker: None,
            entered: 25,
            assessed: 29,
            posts: posts.iter().copied().collect(),
            short_since: None,
        },
    );
}

/// Catapults at 50 hp: alone, the city's strike (~37 on a post) leaves no
/// 20-point margin; shared between two (~18), it does.
const GUN_HP: i32 = 50;

/// `gun-queues-behind-the-column`: a one-tile defile through mountains
/// from six tiles out to a firing post two out, one of ours standing in it
/// two tiles ahead of a Catapult. The train's router treats the friend as a
/// wall and the crossing looks only beside the gun, so with the gene off
/// the gun stands; on, it steps up behind the column.
#[test]
fn a_gun_boxed_behind_the_column_steps_up_only_under_the_gene() {
    for gene in [false, true] {
        let (mut g, cid) = open_walled_city();
        let city = g.cities[&cid].pos;
        let post = at_distance(&g, cid, 2)[0];
        let mut lane = vec![post];
        while lane.len() < 5 {
            let last = *lane.last().unwrap();
            let next = g
                .nbrs(last)
                .into_iter()
                .filter(|pos| g.wdist(*pos, city) == g.wdist(last, city) + 1)
                .min()
                .expect("a tile one further out");
            lane.push(next);
        }
        for tile in g.map.tiles.values_mut() {
            if tile.pos != city && !lane.contains(&tile.pos) && g_wdist_gt(tile.pos, city) {
                tile.terrain = crate::name!("mountain");
            }
        }
        let friend = g.spawn_unit("warrior", 0, lane[2]);
        let gun = g.spawn_unit("catapult", 0, lane[4]);
        let mut ai = train();
        if gene {
            ai.enable_gun_queues_behind_the_column();
        }
        investing(&mut ai, cid, &[(gun, post)]);
        let view = CityView::of(&g, cid).unwrap();
        let moved = ai.post_step(&mut g, 0, gun, &view);
        assert_eq!(g.units[&friend].pos, lane[2], "the friend holds the defile");
        if gene {
            assert_eq!(moved, Some(true), "the gun steps up");
            assert_eq!(g.units[&gun].pos, lane[3], "behind the friend");
        } else {
            assert_eq!(moved, None, "boxed in, the gun stands");
            assert_eq!(g.units[&gun].pos, lane[4]);
        }
    }

    /// Keep the city's own ring passable, so the post's ring stays legal.
    fn g_wdist_gt(pos: Pos, city: Pos) -> bool {
        let (dq, dr) = (pos.0 - city.0, pos.1 - city.1);
        (dq.abs() + dr.abs() + (dq + dr).abs()) / 2 > 1
    }
}
