//! A pillaged Spaceport's repair, as the host's queue shows it.

use super::*;

#[cfg(any())]
fn the_cap_leaves_a_spaceports_own_repair_alone() {
    let mut game = Game::new_full(1, 20, 14, 71_001, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.player_city_ids(0)[0];
    let pos = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|pos| **pos != game.cities[&city].pos)
        .unwrap();
    let pad = crate::name!("spaceport");
    game.players[0].techs.insert(crate::name!("rocketry"));
    // The host repairs a district by producing it at its plot.
    let head = Item::District { district: pad, pos };
    game.cities.get_mut(&city).unwrap().queue = vec![head.clone()];

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(pad, pos);
    let tile = game.map.tiles.get_mut(&pos).unwrap();
    tile.district = Some(pad);
    tile.pillaged = true;
    assert!(!ai
        .science_spaceport_retained_cities(&game, 0)
        .contains(&city));
    ai.rebalance_science_spaceport_queues(&mut game, 0, &plan);
    assert_eq!(game.cities[&city].queue.first(), Some(&head));
}
