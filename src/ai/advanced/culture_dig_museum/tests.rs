use super::*;
use crate::ai::advanced::{GrandStrategy, StrategicPlan};
use crate::game::{Action, Item};

fn culture_seat_with_a_city(enabled: bool) -> (AdvancedAi, Game, u32) {
    let mut game = Game::new_full(2, 30, 16, 79_104, 200, 0, false);
    let position = game
        .map
        .tiles
        .values()
        .find(|tile| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.unit_ids_at(tile.pos).is_empty()
        })
        .map(|tile| tile.pos)
        .expect("a land tile");
    let settler = game.spawn_test_unit("settler", 0, position);
    game.current = 0;
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let city = game.city_at(position).unwrap();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    if enabled {
        ai.enable_culture_digs_one_museum();
    }
    (ai, game, city)
}

#[cfg(any())]
fn the_first_museum_is_the_dig_museum() {
    let (ai, game, _) = culture_seat_with_a_city(true);
    let dig = crate::name!("archaeological_museum");
    let art = crate::name!("art_museum");

    assert_eq!(ai.dig_museum_bonus(&game, 0, dig), DIG_MUSEUM_BONUS);
    assert_eq!(ai.dig_museum_bonus(&game, 0, art), 0.0);
}

#[cfg(any())]
fn one_dig_museum_built_or_queued_ends_the_bonus() {
    let dig = crate::name!("archaeological_museum");

    let (ai, mut game, city) = culture_seat_with_a_city(true);
    game.cities
        .get_mut(&city)
        .unwrap()
        .queue
        .push(Item::Building { building: dig });
    assert_eq!(ai.dig_museum_bonus(&game, 0, dig), 0.0, "queued");

    let (ai, mut game, city) = culture_seat_with_a_city(true);
    game.cities.get_mut(&city).unwrap().buildings.push(dig);
    assert_eq!(ai.dig_museum_bonus(&game, 0, dig), 0.0, "built");
}

#[cfg(any())]
fn off_or_another_lane_adds_nothing() {
    let dig = crate::name!("archaeological_museum");

    let (mut ai, game, _) = culture_seat_with_a_city(false);
    ai.victory_planning = false;
    assert_eq!(ai.dig_museum_bonus(&game, 0, dig), 0.0, "gene off");

    let (_, game, _) = culture_seat_with_a_city(true);
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_culture_digs_one_museum();
    assert_eq!(science.dig_museum_bonus(&game, 0, dig), 0.0, "science seat");
}

#[cfg(any())]
fn the_delegated_governor_lends_the_flag_only_to_a_culture_seat() {
    let (ai, game, _) = culture_seat_with_a_city(true);
    assert!(ai.dig_museum_lane_active(&game));

    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_culture_digs_one_museum();
    assert!(!science.dig_museum_lane_active(&game));
}

/// `slot-kind-tiebreak` on the strategic Gold pass: the Archaeological Museum
/// is bought while this gene wants one, and the Art Museum after that.
#[cfg(any())]
fn gold_buys_the_dig_museum_once_and_art_museums_after_it() {
    let dig = crate::name!("archaeological_museum");
    let art = crate::name!("art_museum");
    let (mut game, cities) =
        crate::ai::industrial_zones::tests::producer_empire("STRATEGICGOLDMUSEUM", 475_301, 2);
    game.players[0].techs = game.rules.techs.keys().copied().collect();
    game.players[0].civics = game.rules.civics.keys().copied().collect();
    game.players[0].gold = 9_000.0;
    game.current = 0;
    let (city, other) = (cities[0], cities[1]);
    crate::game::install_test_district(&mut game, city, "theater_square");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    let entry = |name: &str| {
        (
            format!("building:{name}"),
            crate::game::HostPurchaseEntry {
                gold: Some(580.0),
                faith: None,
            },
        )
    };
    for cid in &cities {
        let menu = if *cid == city {
            vec![entry("archaeological_museum"), entry("art_museum")]
        } else {
            Vec::new()
        };
        std::sync::Arc::make_mut(&mut game.host_purchasable)
            .insert(*cid, menu.into_iter().collect());
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
    };
    let bought = |tiebreak: bool, owned: bool| {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_culture_digs_one_museum();
        ai.disable_culture_digs_every_site();
        ai.base.slot_kind_tiebreak = tiebreak;
        let mut board = game.clone();
        if owned {
            board.cities.get_mut(&other).unwrap().buildings.push(dig);
        }
        assert!(ai.advanced_gold_spending(&mut board, 0, &plan));
        [dig, art].map(|name| board.cities[&city].buildings.contains(&name))
    };
    assert!(bought(true, false)[0], "the one it wants");
    assert_eq!(bought(true, true), [false, true], "every later one");
    assert!(bought(false, true)[0], "off: one for digs again");
}
