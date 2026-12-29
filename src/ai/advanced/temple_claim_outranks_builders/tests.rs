use super::super::diplo_wonder_claim::MAHABODHI_TEMPLE;
use super::*;
use crate::ai::advanced::tests::{strategic_wonder_fixture, wonder_plan};

fn unit(name: &str) -> Item {
    Item::Unit {
        unit: Name::new(name),
    }
}

/// Three cities, one able to build the Mahabodhi Temple, every owned plot a
/// bare hill worth a Mine, and a Builder at the head of that city's queue.
fn board() -> (Game, u32, Item) {
    let (mut game, city) = strategic_wonder_fixture(6_401, MAHABODHI_TEMPLE);
    let temple = game
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == MAHABODHI_TEMPLE))
        .expect("fixture: the Temple is producible");
    let Item::Wonder { pos: site, .. } = &temple else {
        unreachable!()
    };
    let site = *site;
    game.players[0].techs.insert(crate::name!("mining"));
    for cid in game.player_city_ids(0) {
        let center = game.cities[&cid].pos;
        for &position in &game.cities[&cid].owned_tiles {
            let tile = game.map.tiles.get_mut(&position).unwrap();
            if position == center
                || position == site
                || tile.district.is_some()
                || game.rules.terrains[&tile.terrain].water
            {
                continue;
            }
            tile.terrain = crate::name!("grassland");
            tile.hills = true;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        game.cities.get_mut(&cid).unwrap().pop = 5;
    }
    for uid in game.player_unit_ids(0) {
        if game.units[&uid].kind == "builder" {
            game.remove_unit(uid);
        }
    }
    // Twelve turns of this city's work, as the host quoted it.
    let cost = 12.0 * game.city_yields(city).production;
    game.edit_rules()
        .wonders
        .get_mut(MAHABODHI_TEMPLE)
        .unwrap()
        .cost = cost;
    game.cities.get_mut(&city).unwrap().queue = vec![unit("builder")];
    (game, city, temple)
}

/// The Religious seat of the live games: the wonder claim, and the Builder
/// claim that runs before it.
fn seat(races: bool) -> AdvancedAi {
    let mut seat = AdvancedAi::targeting(VictoryTarget::Religion);
    seat.enable_diplo_seat_wonder_claim();
    seat.enable_religion_seat_claims_the_mahabodhi();
    seat.enable_builders_cover_the_worked_backlog();
    seat.enable_backlog_builder_takes_the_queue();
    if races {
        seat.enable_temple_claim_outranks_builders();
    }
    seat
}

fn head_after_the_claim(game: &Game, city: u32, seat: &AdvancedAi) -> Item {
    let mut claimed = game.clone();
    let plan = wonder_plan(GrandStrategy::Religion, game.turn);
    seat.claim_diplo_wonder(&mut claimed, 0, &plan);
    claimed.cities[&city].queue[0].clone()
}

#[cfg(any())]
fn temple_claim_outranks_builders_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "temple-claim-outranks-builders",
        |ai| ai.temple_claim_outranks_builders,
    );
}

/// The live fault and its repair: the backlog's Builder keeps the Temple out
/// of the queue, and with the gene on it no longer does.
#[cfg(any())]
fn the_temple_takes_the_queue_from_a_backlog_builder() {
    let (game, city, temple) = board();
    let plan = wonder_plan(GrandStrategy::Religion, game.turn);
    assert!(
        seat(false).backlog_builder_holds(&game, 0, city, &plan, &unit("builder")),
        "fixture: the backlog holds its Builder"
    );
    assert_eq!(
        head_after_the_claim(&game, city, &seat(false)),
        unit("builder")
    );
    assert_eq!(head_after_the_claim(&game, city, &seat(true)), temple);
}

/// A Builder that finishes this turn is let finish, and a Settler keeps its
/// queue.
#[cfg(any())]
fn a_finishing_builder_and_a_settler_stay_ahead() {
    let (mut game, city, _) = board();
    let cost = game.item_cost_for_city(0, city, &unit("builder"));
    let key = Game::item_progress_key(&unit("builder"));
    game.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(key, cost - 0.5);
    assert_eq!(
        head_after_the_claim(&game, city, &seat(true)),
        unit("builder")
    );

    let (mut game, city, _) = board();
    game.cities.get_mut(&city).unwrap().queue = vec![unit("settler")];
    assert_eq!(
        head_after_the_claim(&game, city, &seat(true)),
        unit("settler")
    );
}

/// Only the Temple, and only while its points count.
#[cfg(any())]
fn it_is_for_the_temple_and_its_points_alone() {
    let (mut game, _, temple) = board();
    let ai = seat(true);
    assert!(ai.temple_outranks_builders(&game, &temple));
    assert!(!seat(false).temple_outranks_builders(&game, &temple));
    let Item::Wonder { pos, .. } = &temple else {
        unreachable!()
    };
    let other = Item::Wonder {
        wonder: crate::name!("statue_of_liberty"),
        pos: *pos,
    };
    assert!(!ai.temple_outranks_builders(&game, &other));
    assert!(!ai.temple_outranks_builders(&game, &unit("builder")));
    game.victory_conditions.diplomatic = false;
    assert!(!ai.temple_outranks_builders(&game, &temple));
}
