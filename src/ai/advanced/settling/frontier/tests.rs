//! New frontiers, prior contact and the actual one-turn route comparison.

use super::super::{
    AdvancedAi, Game, Pos, SettlerDecisionCache, SettlerSiteGround, SettlerWalkCosts,
};
use super::price_new_border;

const RIVAL: Pos = (21, 10);
const HOME: Pos = (8, 10);
const FORWARD: Pos = (14, 10);
const BACK: Pos = (12, 10);

fn board() -> Game {
    let mut g = Game::new_full(2, 36, 20, 48551, 250, 0, false);
    g.turn = 45;
    g.current = 0;
    for u in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(u);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.wonder = None;
        tile.cliff_edges = [false; 6];
    }
    g.found_city_for(1, RIVAL, None);
    g.players[0].explored.insert(RIVAL);
    g.players[0].met.insert(1);
    g
}

fn prices(g: &Game) -> [(Pos, f64); 2] {
    let mut sites = [(FORWARD, 102.0), (BACK, 100.0)];
    price_new_border(g, 0, &mut sites);
    sites
}

#[test]
fn compare_against_the_closest_existing_pair_and_keep_strong_sites() {
    let mut g = board();
    let initial = [(FORWARD, 102.0), (BACK, 100.0)];
    assert_eq!(prices(&g), initial, "the capital needs no border price");
    g.found_city_for(0, HOME, None);
    assert_eq!(prices(&g), [(BACK, 96.0), (FORWARD, 94.0)]);
    let mut sites = [(FORWARD, 109.0), ((4, 10), 100.0)];
    price_new_border(&g, 0, &mut sites);
    assert_eq!(sites, [(FORWARD, 101.0), ((4, 10), 100.0)]);
    let mut only = [(FORWARD, 50.0)];
    price_new_border(&g, 0, &mut only);
    assert_eq!(only, [(FORWARD, 50.0)]);
    g.found_city_for(0, (15, 10), None);
    assert_eq!(prices(&g), initial, "both sites are behind our front");
}

#[test]
fn only_known_major_rivals_free_to_attack_in_the_opening_count() {
    let mut g = board();
    g.found_city_for(0, HOME, None);
    let initial = [(FORWARD, 102.0), (BACK, 100.0)];
    g.players[0].explored.remove(&RIVAL);
    assert_eq!(prices(&g), initial);
    g.players[0].explored.insert(RIVAL);
    g.players[0].met.remove(&1);
    assert_eq!(prices(&g), initial);
    g.players[0].met.insert(1);
    g.players[0].friends_until.insert(1, 46);
    assert_eq!(prices(&g), initial);
    g.turn = 46;
    assert_ne!(prices(&g), initial);
    g.at_war.insert((0, 1));
    assert_eq!(prices(&g), initial);
    g.at_war.clear();
    g.players[1].is_minor = true;
    assert_eq!(prices(&g), initial);
    g.players[1].is_minor = false;
    g.turn = g.standard_duration(200) + 1;
    assert_eq!(prices(&g), initial);
}

#[test]
fn the_routed_pick_changes_only_when_the_walk_rule_is_armed() {
    let mut g = board();
    g.found_city_for(0, HOME, None);
    let uid = g.spawn_test_unit("settler", 0, (13, 10));
    g.units.get_mut(&uid).unwrap().moves_left = 2.0;
    g.players[0].explored.extend([BACK, FORWARD, (13, 10)]);
    let choose = |ai: &AdvancedAi| {
        let mut cache = SettlerDecisionCache::default();
        cache
            .scanned
            .insert((4, None), vec![(FORWARD, 102.0), (BACK, 100.0)]);
        ai.rank_reachable_settle_site_with_cache(
            &g,
            0,
            uid,
            4,
            None,
            SettlerSiteGround::Any,
            &mut SettlerWalkCosts::new(),
            &mut cache,
        )
        .unwrap()
        .0
    };
    let mut ai = AdvancedAi::new();
    ai.settlement_safety = true;
    ai.disable_settler_walks_to_the_better_site();
    assert_eq!(choose(&ai), FORWARD);
    ai.enable_settler_walks_to_the_better_site();
    assert_eq!(choose(&ai), BACK);
}
