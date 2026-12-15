//! `claimed-granary-keeps-the-queue`: the bound claim's Granary keeps the
//! head against the first Campus, Library and University pass rule, the
//! Domination Monument and the Science Plaza.

use super::campus_and_library_before_the_claims::{ScienceFirstItem, ScienceFirstReach};
use super::*;

#[cfg(any())]
fn claimed_granary_keeps_the_queue_is_opt_in() {
    super::test_support::opt_in_off_in_both_controllers("claimed-granary-keeps-the-queue", |ai| {
        ai.claimed_granary_keeps_the_queue
    });
}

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
    ai.enable_campus_and_library_before_the_claims();
    if gene {
        ai.enable_claimed_granary_keeps_the_queue();
    }
    ai
}

/// The live shape (Frankfurt, `civvis-t11-20261206T123110Z` t52): a city at
/// its housing heads its Granary. Off, the first Campus, Library and
/// University pass rule and the Domination Monument name the Granary; on,
/// neither does.
#[cfg(any())]
fn the_science_and_monument_passes_leave_the_claimed_granary() {
    let (game, capital) = bound_board();
    let plan = quiet_plan(&game);
    assert!(
        seat(false)
            .bound_granary_item(&game, 0, capital, &plan)
            .is_some(),
        "fixture: the capital is housing-bound with a Granary in reach"
    );
    for (gene, expect) in [(false, true), (true, false)] {
        let ai = seat(gene);
        for what in [ScienceFirstItem::FirstCampus, ScienceFirstItem::Library] {
            assert_eq!(
                ai.campus_and_library_passes(
                    &game,
                    0,
                    capital,
                    &plan,
                    &granary(),
                    ScienceFirstReach::Economy,
                    what,
                )
                .is_some(),
                expect,
                "gene {gene}, {what:?}"
            );
        }
        assert_eq!(
            ai.domination_monument_passes(&game, 0, capital, &plan, &granary(), true)
                .is_some(),
            expect,
            "gene {gene}, the Monument"
        );
        assert_eq!(
            ai.claimed_granary_heads(&game, 0, capital, &plan),
            gene,
            "gene {gene}, the Plaza's test"
        );
    }
}

/// The claim itself: on, the Domination Monument does not take the bound
/// Granary's head; off, it does.
#[cfg(any())]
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

/// A city with room under its housing is not bound: the Granary passes as
/// before, gene on or off.
#[cfg(any())]
fn a_city_with_room_still_lets_the_granary_wait() {
    let (mut game, capital) = bound_board();
    game.cities.get_mut(&capital).unwrap().pop = 1;
    let housing = game.city_housing(&game.cities[&capital]);
    assert!(2.0 < housing, "fixture: room under the housing");
    let plan = quiet_plan(&game);
    for gene in [false, true] {
        let ai = seat(gene);
        assert!(ai.bound_granary_item(&game, 0, capital, &plan).is_none());
        assert!(
            ai.domination_monument_passes(&game, 0, capital, &plan, &granary(), true)
                .is_some(),
            "gene {gene}"
        );
        assert!(
            ai.campus_and_library_passes(
                &game,
                0,
                capital,
                &plan,
                &granary(),
                ScienceFirstReach::Economy,
                ScienceFirstItem::FirstCampus,
            )
            .is_some(),
            "gene {gene}"
        );
        assert!(!ai.claimed_granary_heads(&game, 0, capital, &plan));
    }
}

/// The threatened city is not bound either: the bound claim stands aside
/// there, and so does this gene.
#[cfg(any())]
fn the_threatened_city_is_left_to_the_other_claims() {
    let (game, capital) = bound_board();
    let mut plan = quiet_plan(&game);
    plan.threatened_city = Some(capital);
    let ai = seat(true);
    assert!(!ai.claimed_granary_holds(&game, 0, capital, &plan, &granary()));
    assert!(ai
        .domination_monument_passes(&game, 0, capital, &plan, &granary(), true)
        .is_some());
}
