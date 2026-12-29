use super::*;

/// Reference walk before checking the named district directly. What is pillaged does
/// not matter: a building stops by its own mark alone.
fn by_family(g: &Game, city: &City, building: Name) -> bool {
    let Some(parent) = g.rules.buildings[building].district else {
        return true;
    };
    if parent == "city_center" {
        return true;
    }
    let wanted = g.district_family(parent);
    (city.districts.keys()).any(|district| g.district_family(*district) == wanted)
}

#[cfg(any())]
fn named_district_agrees_with_family_walk_for_every_building() {
    let mut game = Game::new_full(2, 40, 24, 73_540, 250, 0, false);
    let capital = (15, 14);
    let first = (15, 15);
    let second = (16, 14);
    let other = (15, 13);
    for pos in [capital, first, second, other] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.wonder = None;
        tile.pillaged = false;
    }
    let id = game.place_city(0, capital, None);
    let mut city = game.cities[&id].clone();
    for district in game.rules.districts.keys().copied() {
        let family = game.district_family(district);
        city.districts.clear();
        city.districts.insert(district, first);
        for layout in 0..3 {
            match layout {
                1 => city.districts.insert(district, second),
                2 => city.districts.insert(family, other),
                _ => {}
            }
            for mask in 0..16 {
                game.map.tiles.get_mut(&first).unwrap().pillaged = mask & 1 != 0;
                game.map.tiles.get_mut(&second).unwrap().pillaged = mask & 2 != 0;
                game.map.tiles.get_mut(&other).unwrap().pillaged = mask & 4 != 0;
                city.encampment_pillaged = mask & 8 != 0;
                for &building in game.rules.buildings.keys() {
                    assert_eq!(
                        game.building_district_is_active(&city, building),
                        by_family(&game, &city, building),
                        "{building} in {district}, layout {layout}, damage mask {mask}"
                    );
                }
            }
        }
    }
}
