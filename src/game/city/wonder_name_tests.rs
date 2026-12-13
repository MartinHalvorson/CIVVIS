use super::*;
use std::sync::Arc;

#[test]
fn catalogue_keys_and_text_offer_the_same_sites_in_order() {
    let mut game = Game::new_full(1, 24, 16, 91_986, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let cid = game.found_city_for(0, center, None);
    game.remove_unit(settler);
    game.players[0].techs = game.rules.techs.keys().copied().collect();
    game.players[0].civics = game.rules.civics.keys().copied().collect();
    let site = *game.cities[&cid]
        .owned_tiles
        .iter()
        .find(|pos| **pos != center)
        .unwrap();
    let tile = game.map.tiles.get_mut(&site).unwrap();
    *tile = Tile::new(site);
    tile.owner_city = Some(cid);
    tile.terrain = crate::name!("desert");

    let check = |g: &Game| {
        for name in g.rules.wonders.keys() {
            let sites = g.wonder_sites(cid, name);
            assert_eq!(sites, g.wonder_sites(cid, name.as_str()), "{name}");
        }
    };
    let petra = crate::name!("petra");
    check(&game);
    assert!(game.wonder_sites(cid, petra).contains(&site));
    Arc::make_mut(&mut game.blocked_wonders)
        .entry(cid)
        .or_default()
        .insert(petra);
    check(&game);
    assert!(game.wonder_sites(cid, petra).is_empty());
    Arc::make_mut(&mut game.host_wonder_sites)
        .entry(cid)
        .or_default()
        .entry(petra)
        .or_default()
        .extend([site, (1000, 1000)]);
    check(&game);
    assert_eq!(game.wonder_sites(cid, petra), vec![site]);
    Arc::make_mut(&mut game.host_unavailable_wonders).insert(petra);
    check(&game);
    assert!(game.wonder_sites(cid, petra).is_empty());
}
