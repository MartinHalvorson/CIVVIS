//! A Farm stands on Floodplains and Volcanic Soil without removing them.
//!
//! Over 600 live games every Farm on open desert stood on one of the two: 608
//! on Floodplains and 28 on Volcanic Soil, none on bare desert.
use super::*;

#[cfg(any())]
fn a_farm_leaves_the_ground_it_stands_on() {
    for (terrain, feature) in [
        ("desert", "floodplains"),
        ("grassland", "grassland_floodplains"),
        ("plains", "plains_floodplains"),
        ("desert", "volcanic_soil"),
    ] {
        let mut game = Game::new_full(2, 24, 16, 6_106, 250, 0, false);
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|id| game.units[id].kind == "settler")
            .unwrap();
        let center = game.units[&settler].pos;
        game.found_city_for(0, center, None);
        let city = game.player_city_ids(0)[0];
        let pos = *game.cities[&city]
            .owned_tiles
            .iter()
            .find(|pos| **pos != center && game.units_at(**pos).is_empty())
            .expect("an empty tile of the city");
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = Name::new(terrain);
        tile.feature = Some(Name::new(feature));
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        game.players[0].techs.insert(crate::name!("pottery"));
        let farm = crate::name!("farm");
        assert!(game.valid_improvements(0, pos).contains(&farm), "{feature}");

        let bare = game.modeled_tile_yields(pos).food;
        let gain = game.improvement_yield_change(0, pos, farm).food;
        assert_eq!(gain, 1.0, "{feature}: a Farm adds its Food");

        let builder = game.spawn_unit("builder", 0, pos);
        game.do_improve(0, builder, "farm").unwrap();
        let tile = &game.map.tiles[&pos];
        assert_eq!(tile.improvement, Some(farm));
        assert_eq!(tile.feature, Some(Name::new(feature)));
        assert_eq!(game.modeled_tile_yields(pos).food, bare + 1.0, "{feature}");
    }
}
