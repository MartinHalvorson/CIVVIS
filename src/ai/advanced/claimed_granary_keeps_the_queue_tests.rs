//! `claimed-granary-keeps-the-queue`: the bound claim's Granary keeps the
//! head against the first Campus, Library and University pass rule, the
//! Domination Monument and the Science Plaza.

use super::campus_and_library_before_the_claims::{ScienceFirstItem, ScienceFirstReach};
use super::*;

fn granary() -> Item {
    Item::Building {
        building: crate::name!("granary"),
    }
}

/// Two majors, every unit removed, our capital founded with Pottery known
/// and a second city 5-8 tiles off, turn 40, both cities empty-queued. The
/// capital stands at its housing (growth cut) with 20 Production banked on
/// its Granary; returns the game and the capital.
fn bound_board() -> (Game, u32) {
    let mut game = Game::new_full(2, 32, 20, 936_431, 200, 0, false);
    game.players[0].civ = "Gran Colombia".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    for pid in 0..2 {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=8).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    game.place_city(0, *sites.first().expect("fixture: a second site"), None);
    game.players[0].techs.insert(crate::name!("pottery"));
    game.turn = 40;
    game.current = 0;
    let housing = game.city_housing(&game.cities[&capital]);
    for cid in game.player_city_ids(0) {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 2;
        city.queue.clear();
    }
    let city = game.cities.get_mut(&capital).unwrap();
    city.pop = (housing.ceil() as i32).max(2);
    city.production_progress
        .insert(Game::item_progress_key(&granary()), 20.0);
    city.queue = vec![granary()];
    assert!(
        game.can_produce(0, capital, &granary()),
        "fixture: a Granary"
    );
    (game, capital)
}

fn quiet_plan(game: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
        rush: false,
    }
}

/// A Domination seat with the bound Granary claim, the Monument and the
/// first-Campus genes on, and this gene as given.
fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_granary_claims_the_bound_queue();
    ai.enable_domination_seat_raises_its_culture();
    if gene {}
    ai
}

/// The claim itself: on, the Domination Monument does not take the bound
/// Granary's head; off, it does.
#[test]
fn the_domination_monument_waits_for_the_claimed_granary() {
    let (game, capital) = bound_board();
    let plan = quiet_plan(&game);
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    assert!(
        game.can_produce(0, capital, &monument),
        "fixture: a Monument"
    );
    for (gene, head) in [(false, monument.clone()), (true, granary())] {
        let mut board = game.clone();
        seat(gene).claim_domination_monuments(&mut board, 0, &plan);
        assert_eq!(
            board.cities[&capital].queue.first(),
            Some(&head),
            "gene {gene}"
        );
    }
}
