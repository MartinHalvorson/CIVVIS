use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::GrandStrategy;

/// Our capital at population 10 with a standing Spaceport, the Earth
/// Satellite landed and Satellites researched, its queue led by a Builder;
/// a peaceful plan.
fn pad_city_after_the_satellite() -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(
        2,
        24,
        16,
        crate::rng::fixture_seed("EVERYLAUNCHHOLD", 52_341),
        250,
        0,
        false,
    );
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let capital = g.player_city_ids(0)[0];
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.players[0].techs.insert(crate::name!("satellites"));
    g.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());
    let center = g.cities[&capital].pos;
    let site = g.cities[&capital]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| {
            *pos != center
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| !g.rules.is_water(tile) && g.rules.is_passable(tile))
        })
        .expect("fixture: a land tile for the pad");
    let pad = crate::name!("spaceport");
    {
        let tile = g.map.tiles.get_mut(&site).unwrap();
        tile.district = Some(pad);
        tile.improvement = None;
    }
    let city = g.cities.get_mut(&capital).unwrap();
    city.districts.insert(pad, site);
    city.pop = 10;
    city.queue.clear();
    city.queue.push(Item::Unit {
        unit: crate::name!("builder"),
    });
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, capital, plan)
}

fn moon_landing() -> Item {
    Item::Project {
        project: crate::name!("launch_moon_landing"),
    }
}
