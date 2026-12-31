//! What a view keeps of its rivals' cities is dropped where the land around them changes.

use super::*;

/// Player 0 has a Trading Post abroad and a Trade Route to the rival's city, and a Scout
/// beside that city. Also the rival's City Center and a tile far from both cities.
fn board() -> (Game, Pos, Pos) {
    let mut g = Game::new_with(GameOptions {
        barbarians: false,
        ..GameOptions::new(2, 40, 24, 86_941, 200, 0)
    });
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let (home, abroad, far) = ((8, 12), (20, 12), (31, 12));
    let origin = g.place_city(0, home, None);
    let dest = g.place_city(1, abroad, None);
    g.record_contact(0, 1);
    g.spawn_unit("scout", 0, (22, 12));
    g.players[0]
        .counters
        .insert(format!("trading_post_city:{dest}"), 1);
    g.routes.push(TradeRoute {
        origin,
        dest,
        owner: 0,
        ends: g.turn + 30,
    });
    assert!(g.trading_post_route_ctx(0).has_foreign_posts);
    assert!(g.wdist(abroad, far) > 5 && g.wdist(home, far) > 5);
    (g, abroad, far)
}

/// Whether player 0's next view would still know what the rival's city makes, had
/// `change` befallen the tile at `pos` in it.
fn kept_after(g: &Game, pos: Pos, change: impl Fn(&mut Tile)) -> bool {
    let mut view = g.player_decision_view(0);
    let kept = || {
        let rates = g.query_memo.public_city_rates.borrow();
        let slot = rates.view_modeled[0].as_ref().unwrap();
        slot.rivals.get(1).is_some_and(Option::is_some)
    };
    assert!(kept(), "fixture: the view knows the rival's city");
    // The view was written once more after that, for the land beyond its sight.
    let mut rates = g.query_memo.public_city_rates.borrow_mut();
    let slot = rates.view_modeled[0].as_mut().unwrap();
    slot.last_view_tiles_chain = view.map.tiles.write_chain();
    drop(rates);
    change(view.map.tiles.get_mut(&pos).unwrap());
    let rules = Arc::as_ptr(&g.rules) as usize;
    g.sync_view_modeled_tiles(&view, 0, rules, None);
    kept()
}

#[test]
fn a_mountain_drops_only_what_was_kept_of_cities_near_it() {
    let (g, abroad, far) = board();
    let mountain = |tile: &mut Tile| tile.terrain = crate::name!("mountain");
    assert!(kept_after(&g, far, mountain));
    let beside = g.nbrs(abroad)[0];
    assert!(!kept_after(&g, beside, mountain));
}

#[test]
fn a_feitoria_or_a_flood_anywhere_drops_every_rival() {
    let (g, _, far) = board();
    assert!(!kept_after(&g, far, |tile| tile.submerged = true));
    let (g, _, far) = board();
    let feitoria = |tile: &mut Tile| tile.improvement = Some(crate::name!("feitoria"));
    assert!(!kept_after(&g, far, feitoria));
}
