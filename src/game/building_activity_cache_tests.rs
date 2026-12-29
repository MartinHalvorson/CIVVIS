use super::*;

#[derive(Clone, Copy)]
struct CountedName<'a> {
    name: Name,
    reads: &'a std::cell::Cell<usize>,
}

impl crate::name::AsName for CountedName<'_> {
    fn as_name(self) -> Name {
        self.reads.set(self.reads.get() + 1);
        self.name
    }
}

#[cfg(any())]
fn clear_pillage_flag_skips_the_family_query_entirely() {
    let (mut game, cid, positions) = board();
    let reads = std::cell::Cell::new(0);
    let district = CountedName {
        name: crate::name!("encampment"),
        reads: &reads,
    };
    game.map.tiles.get_mut(&positions[0]).unwrap().pillaged = false;
    game.cities.get_mut(&cid).unwrap().encampment_pillaged = false;
    assert!(game.district_is_active(&game.cities[&cid], district, positions[0]));
    assert_eq!(
        reads.get(),
        0,
        "clear flag must not even resolve the district name"
    );

    game.cities.get_mut(&cid).unwrap().encampment_pillaged = true;
    assert!(!game.district_is_active(&game.cities[&cid], district, positions[0]));
    assert_eq!(reads.get(), 1, "set flag must consult the district family");

    reads.set(0);
    game.map.tiles.get_mut(&positions[0]).unwrap().pillaged = true;
    assert!(!game.district_is_active(&game.cities[&cid], district, positions[0]));
    assert_eq!(
        reads.get(),
        0,
        "tile pillage remains the first short circuit"
    );
}

/// The pre-optimization scan, retained as an independent oracle. The marks of the
/// districts do not matter to the buildings in them.
fn scanned_activity(game: &Game, city: &City, building: Name) -> bool {
    let Some(family) = game.rules.buildings[building].district else {
        return true;
    };
    if family == "city_center" {
        return true;
    }
    let wanted = game.district_family(family);
    (city.districts.keys()).any(|district| game.district_family(*district) == wanted)
}

fn board() -> (Game, u32, Vec<Pos>) {
    let mut game = Game::new_full(2, 24, 16, 91_192, 100, 0, false);
    let pos = game
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .unwrap()
        .pos;
    let city = game.place_city(0, pos, None);
    let positions = game.nbrs(pos).to_vec();
    (game, city, positions)
}

#[cfg(any())]
fn building_activity_matches_scan_for_every_stock_district_and_building() {
    let (mut game, cid, positions) = board();
    let districts: Vec<Name> = game.rules.districts.keys().copied().collect();
    let buildings: Vec<Name> = game.rules.buildings.keys().copied().collect();
    assert!(!districts.is_empty() && !buildings.is_empty());
    for district in districts {
        game.cities.get_mut(&cid).unwrap().districts.clear();
        // Repeatable placements, and every state of repair.
        for &pos in &positions[..2] {
            game.cities
                .get_mut(&cid)
                .unwrap()
                .districts
                .insert(district, pos);
        }
        for (first, second, encampment) in [
            (false, false, false),
            (true, false, false),
            (true, true, false),
            (false, false, true),
            (false, false, false),
        ] {
            game.map.tiles.get_mut(&positions[0]).unwrap().pillaged = first;
            game.map.tiles.get_mut(&positions[1]).unwrap().pillaged = second;
            game.cities.get_mut(&cid).unwrap().encampment_pillaged = encampment;
            for &building in &buildings {
                let city = &game.cities[&cid];
                assert_eq!(game.building_district_is_active(city, building),
                    scanned_activity(&game, city, building),
                    "district={district}, building={building}, pillaged={first}/{second}, encampment={encampment}");
            }
        }
    }
    game.cities.get_mut(&cid).unwrap().districts.clear();
    for building in buildings {
        assert_eq!(
            game.building_district_is_active(&game.cities[&cid], building),
            scanned_activity(&game, &game.cities[&cid], building)
        );
    }
}

#[cfg(any())]
fn a_building_has_its_district_by_name_or_by_replacement() {
    let (mut game, cid, positions) = board();
    let library = crate::name!("library");
    for (district, housed) in [("campus", true), ("seowon", true), ("harbor", false)] {
        let city = game.cities.get_mut(&cid).unwrap();
        city.districts.clear();
        city.districts.insert(Name::new(district), positions[0]);
        for pillaged in [false, true] {
            game.map.tiles.get_mut(&positions[0]).unwrap().pillaged = pillaged;
            let active = game.building_district_is_active(&game.cities[&cid], library);
            assert_eq!(active, housed, "{district}");
        }
    }
}
