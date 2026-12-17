use super::*;
use crate::game::HostMenuEntry;
use crate::Pos;

// The fixtures below sit on the right side of each bar: a 12-turn quote over
// the cap, and a 0.8x enemy between the first tier's bar and the climb's.
const _: () = assert!(12.0 > WAR_FRONT_CLIMB_MAX_TURNS);
const _: () = assert!(0.8 >= super::super::walls_for_the_war_front::WAR_FRONT_RATIO);
const _: () = assert!(0.8 < WAR_FRONT_CLIMB_RATIO);

/// Our capital and a walled second city, a rival city to the east, at war,
/// one rival warrior seven tiles from the second city, and Castles known.
/// The host quotes Medieval Walls at `wall_turns`.
fn walled_front(at_war: bool, soldier: Pos, wall_turns: f64) -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 48, 24, 4063, 650, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.clear_mirror_cities();
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let capital = game.found_city_for(0, (12, 10), None);
    let front = game.found_city_for(0, (24, 10), None);
    game.found_city_for(1, (35, 10), None);
    {
        let city = game.cities.get_mut(&front).unwrap();
        city.pop = 4;
        city.buildings.push(crate::name!("walls"));
        city.wall_hp = 100;
    }
    game.current = 0;
    game.turn = 110;
    game.record_contact(0, 1);
    for tech in ["mining", "masonry", "construction", "castles"] {
        game.players[0].techs.insert(Name::new(tech));
    }
    Arc::make_mut(&mut game.observed_military_power).insert(0, 100.0);
    Arc::make_mut(&mut game.observed_military_power).insert(1, 250.0);
    if at_war {
        game.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    }
    assert_eq!(game.is_at_war(0, 1), at_war);
    assert!(game.wdist(game.cities[&capital].pos, soldier) > WAR_FRONT_TILES);
    let unit = game.spawn_test_unit("warrior", 1, soldier);
    game.host_observed = Arc::new(game.wdisk((24, 10), 8).into_iter().collect());
    game.apply(
        0,
        &Action::Produce {
            city: front,
            item: builder(),
        },
    )
    .unwrap();
    quote(&mut game, front, &medieval(), wall_turns);
    quote(&mut game, front, &builder(), 6.0);
    (game, front, unit)
}

fn war_front() -> (Game, u32, u32) {
    walled_front(true, (31, 10), 5.0)
}

fn quote(game: &mut Game, city: u32, item: &Item, turns: f64) {
    Arc::make_mut(&mut game.host_buildable)
        .entry(city)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: None,
                turns: Some(turns),
            },
        );
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai
}

fn medieval() -> Item {
    Item::Building {
        building: crate::name!("medieval_walls"),
    }
}

fn builder() -> Item {
    Item::Unit {
        unit: crate::name!("builder"),
    }
}

fn head(game: &Game, city: u32) -> Option<&Item> {
    game.cities[&city].queue.first()
}
