//! `border-cities-wall-against-the-stronger-2`: the border climbs the tiers.
use super::*;

/// Our unwalled capital at (12, 10), a second city at (24, 10) behind
/// Ancient Walls, and a rival city `gap` tiles east of it. Both of our
/// cities make 30 Production (a Builder at the head takes two turns) and 100
/// Science; every ancestor of Castles is known. The rival fields `theirs` to
/// our 100 and has denounced us.
fn walled_border(gap: i32, theirs: f64) -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 48, 24, 4063, 650, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.clear_mirror_cities();
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.hills = true;
    }
    let capital = game.found_city_for(0, (12, 10), None);
    let front = game.found_city_for(0, (24, 10), None);
    game.found_city_for(1, (24 + gap, 10), None);
    {
        let city = game.cities.get_mut(&front).unwrap();
        city.pop = 6;
        city.buildings.push(crate::name!("walls"));
        city.wall_hp = 100;
    }
    game.observed_city_yield_adjustments = Arc::new(
        [capital, front]
            .into_iter()
            .map(|cid| {
                (
                    cid,
                    crate::rules::Yields {
                        production: 30.0,
                        science: 100.0,
                        ..Default::default()
                    },
                )
            })
            .collect(),
    );
    game.current = 0;
    game.turn = 150;
    game.record_contact(0, 1);
    let castles = crate::name!("castles");
    let held: Vec<_> = game.rules.tech_ancestors[castles.as_str()]
        .iter()
        .map(|tech| Name::new(tech))
        .collect();
    game.players[0].techs.extend(held);
    game.players[1].denounced_until.insert(0, 180);
    Arc::make_mut(&mut game.observed_military_power).insert(0, 100.0);
    Arc::make_mut(&mut game.observed_military_power).insert(1, theirs);
    assert!(!game.is_at_war(0, 1));
    for cid in [capital, front] {
        game.apply(
            0,
            &Action::Produce {
                city: cid,
                item: builder(),
            },
        )
        .unwrap();
    }
    (game, capital, front)
}

fn climbing() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai
}

fn builder() -> Item {
    Item::Unit {
        unit: crate::name!("builder"),
    }
}

fn medieval() -> Item {
    Item::Building {
        building: crate::name!("medieval_walls"),
    }
}

#[test]
fn version_two_carries_the_first_tier() {
    let (mut game, _, front) = walled_border(4, 130.0);
    {
        let city = game.cities.get_mut(&front).unwrap();
        city.buildings.retain(|b| *b != crate::name!("walls"));
        city.wall_hp = 0;
    }
    game.players[0].techs.insert(crate::name!("masonry"));
    climbing().claim_border_cities_wall_against_the_stronger(&mut game, 0);
    assert_eq!(
        game.cities[&front].queue.first(),
        Some(&Item::Building {
            building: crate::name!("walls")
        })
    );
}
