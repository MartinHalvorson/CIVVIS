use super::super::no_city_limit::NO_CITY_LIMIT_FRONT_TILES;
use super::super::*;

/// A founded capital and a second city four to six tiles away, both idle at
/// population 4 with a soldier on each, on Online turn 40 of a 200-turn
/// game. `majors` players; the others found no city.
fn two_idle_cities(majors: usize) -> (Game, u32, u32) {
    let mut game = Game::new_full(majors, 32, 20, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut second = None;
    for site in sites {
        if game.wdist(site, home) < 4 || game.wdist(site, home) > 6 {
            continue;
        }
        let settler = game.spawn_unit("settler", 0, site);
        if game.apply(0, &Action::FoundCity { unit: settler }).is_ok() {
            second = game
                .player_city_ids(0)
                .into_iter()
                .find(|cid| game.cities[cid].pos == site);
            break;
        }
        game.remove_unit(settler);
    }
    let second = second.expect("a legal second site");
    for cid in [capital, second] {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
        let pos = city.pos;
        game.spawn_unit("warrior", 0, pos);
    }
    game.turn = 40;
    (game, capital, second)
}

fn ai(on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_no_city_limit();
    if on {
        ai.enable_barbarian_front_keeps_the_settlers();
    }
    ai
}

fn settler_queued(game: &Game, cid: u32) -> bool {
    matches!(
        game.cities[&cid].queue.first(),
        Some(Item::Unit { unit }) if *unit == "settler"
    )
}

#[cfg(any())]
fn at_peace_only_the_threatened_city_keeps_its_queue() {
    let (game, capital, second) = two_idle_cities(1);
    let apart = game.wdist(game.cities[&capital].pos, game.cities[&second].pos);
    assert!(
        apart <= NO_CITY_LIMIT_FRONT_TILES,
        "fixture: inside the front"
    );
    let mut plan = ai(true).assess(&game, 0);
    plan.threatened_city = Some(capital);
    assert!(ai(false).no_city_limit_front_holds(&game, 0, &plan, second));
    assert!(ai(false).no_city_limit_front_holds(&game, 0, &plan, capital));
    assert!(!ai(true).no_city_limit_front_holds(&game, 0, &plan, second));
    assert!(ai(true).no_city_limit_front_holds(&game, 0, &plan, capital));
    plan.threatened_city = None;
    assert!(!ai(true).no_city_limit_front_holds(&game, 0, &plan, capital));
    assert!(!ai(false).no_city_limit_front_holds(&game, 0, &plan, capital));
}

#[cfg(any())]
fn at_war_with_a_major_the_whole_front_still_waits() {
    let (mut game, capital, second) = two_idle_cities(2);
    let mut plan = ai(true).assess(&game, 0);
    plan.threatened_city = Some(capital);
    assert!(!ai(true).no_city_limit_front_holds(&game, 0, &plan, second));
    game.record_contact(0, 1);
    for pair in [(0, 1), (1, 0)] {
        game.at_war.insert(pair);
    }
    assert!(AdvancedAi::at_war_with_a_major(&game, 0));
    assert!(ai(true).no_city_limit_front_holds(&game, 0, &plan, second));
}

#[cfg(any())]
fn the_claim_trains_a_settler_beside_a_barbarian_front() {
    let (game, capital, second) = two_idle_cities(1);
    let mut plan = ai(true).assess(&game, 0);
    plan.threatened_city = Some(capital);

    let mut off = game.clone();
    ai(false).claim_holdable_land_settler(&mut off, 0, &plan);
    assert!(!settler_queued(&off, capital));
    assert!(!settler_queued(&off, second), "off, the front holds both");

    let mut on = game.clone();
    ai(true).claim_holdable_land_settler(&mut on, 0, &plan);
    assert!(
        !settler_queued(&on, capital),
        "the threatened city keeps its queue"
    );
    assert!(
        settler_queued(&on, second),
        "its neighbour trains the Settler"
    );
}
