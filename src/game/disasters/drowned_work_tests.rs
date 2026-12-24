//! What a city was building when the sea took the ground.
use super::*;

#[cfg(any())]
fn a_drowned_campus_takes_the_research_lab_in_progress_with_it() {
    for second_campus in [false, true] {
        let mut game = Game::new_full(2, 24, 16, 6_106, 250, 0, false);
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|id| game.units[id].kind == "settler")
            .unwrap();
        let center = game.units[&settler].pos;
        game.found_city_for(0, center, None);
        let city = game.player_city_ids(0)[0];
        let ground: Vec<Pos> = game.cities[&city]
            .owned_tiles
            .iter()
            .copied()
            .filter(|pos| *pos != center)
            .take(2)
            .collect();
        for (index, pos) in ground.iter().enumerate() {
            let built = index == 0 || second_campus;
            let tile = game.map.tiles.get_mut(pos).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.district = built.then(|| crate::name!("campus"));
            tile.coastal_lowland = u8::from(index == 0);
            if built {
                let held = game.cities.get_mut(&city).unwrap();
                held.districts.insert(crate::name!("campus"), *pos);
            }
        }
        let lab = Item::Building {
            building: crate::name!("research_lab"),
        };
        let monument = Item::Building {
            building: crate::name!("monument"),
        };
        let held = game.cities.get_mut(&city).unwrap();
        held.buildings
            .extend([crate::name!("library"), crate::name!("university")]);
        held.queue = vec![lab.clone(), monument.clone()];
        held.production = 90.0;
        held.production_progress
            .insert(Game::item_progress_key(&monument), 7.0);

        game.apply_climate_phase(4);

        assert!(game.map.tiles[&ground[0]].submerged);
        let held = &game.cities[&city];
        assert_eq!(held.queue.contains(&lab), second_campus);
        assert!(held.queue.contains(&monument));
        // The Monument picks up only what it had banked itself.
        assert_eq!(held.production, if second_campus { 90.0 } else { 7.0 });
    }
}
