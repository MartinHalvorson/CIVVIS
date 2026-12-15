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

#[cfg(any())]
fn every_launch_holds_the_pad_is_opt_in() {
    opt_in_off_in_both_controllers("every-launch-holds-the-pad", |ai| {
        ai.every_launch_holds_the_pad
    });
}

/// After the Satellite, the shipped satellite hold lets the Builder keep the
/// pad; on, the Moon Landing takes the head, and the next turn the hold has
/// nothing to do.
#[cfg(any())]
fn the_pad_puts_the_moon_landing_back_at_its_head() {
    let (game, capital, plan) = pad_city_after_the_satellite();
    assert!(
        game.can_produce(0, capital, &moon_landing()),
        "fixture: the pad can build the Moon Landing"
    );

    let mut off = game.clone();
    let mut satellite_only = AdvancedAi::new();
    satellite_only.enable_satellite_holds_the_pad();
    satellite_only.claim_satellite_holds_the_pad(&mut off, 0, &plan);
    AdvancedAi::new().claim_every_launch_holds_the_pad(&mut off, 0, &plan);
    assert_ne!(off.cities[&capital].queue.first(), Some(&moon_landing()));

    let mut ai = AdvancedAi::new();
    ai.enable_every_launch_holds_the_pad();
    let mut on = game.clone();
    ai.claim_every_launch_holds_the_pad(&mut on, 0, &plan);
    assert_eq!(on.cities[&capital].queue.first(), Some(&moon_landing()));
    assert!(
        ai.every_launch_hold(&on, 0).is_none(),
        "already at the head"
    );
}

/// The Satellite comes first while it has not landed.
#[cfg(any())]
fn the_satellite_is_the_first_launch_held() {
    let (mut game, capital, plan) = pad_city_after_the_satellite();
    game.players[0].science_projects.clear();
    let mut ai = AdvancedAi::new();
    ai.enable_every_launch_holds_the_pad();
    ai.claim_every_launch_holds_the_pad(&mut game, 0, &plan);
    assert_eq!(
        game.cities[&capital].queue.first(),
        Some(&Item::Project {
            project: crate::name!("launch_earth_satellite"),
        })
    );
}

/// No legal next launch (Nanotechnology missing after the Moon Landing), or
/// a threatened pad city, leaves the queue alone.
#[cfg(any())]
fn a_locked_launch_or_a_threat_releases_the_hold() {
    let mut ai = AdvancedAi::new();
    ai.enable_every_launch_holds_the_pad();

    let (mut locked, _, _) = pad_city_after_the_satellite();
    locked.players[0]
        .science_projects
        .insert("launch_moon_landing".into());
    assert!(ai.every_launch_hold(&locked, 0).is_none());

    let (mut threatened, capital, mut plan) = pad_city_after_the_satellite();
    plan.threatened_city = Some(capital);
    ai.claim_every_launch_holds_the_pad(&mut threatened, 0, &plan);
    assert_ne!(
        threatened.cities[&capital].queue.first(),
        Some(&moon_landing())
    );
}
