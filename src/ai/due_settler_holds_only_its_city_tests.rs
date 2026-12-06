//! `due-settler-holds-only-its-city`: the due Settler holds the city that
//! will train it, and the other city takes the backlog Builder.
use super::*;

/// A founded capital (twenty Production a turn) and a second city (eight)
/// four or more tiles away, both idle with four citizens, Mining researched,
/// every owned plot a bare Grassland hill, no Settler walking: a Settler is
/// due in both.
fn expanding() -> (Game, u32, u32) {
    let mut game = Game::new_full(1, 24, 16, 936_221, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    for uid in game.player_unit_ids(0) {
        game.remove_unit(uid);
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let sites: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let mut second = None;
    for site in sites {
        if game.wdist(site, home) < 4 {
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
    game.players[0].techs.insert(crate::name!("mining"));
    game.players[0].gold = 0.0;
    for cid in [capital, second] {
        let center = game.cities[&cid].pos;
        let owned: Vec<Pos> = game.cities[&cid].owned_tiles.to_vec();
        for position in owned {
            if position == center || game.map.tiles[&position].district.is_some() {
                continue;
            }
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.hills = true;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.queue.clear();
    }
    for (cid, production) in [(capital, 20.0), (second, 8.0)] {
        let base = game.city_yields(cid).production;
        std::sync::Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                production: production - base,
                ..Default::default()
            },
        );
    }
    (game, capital, second)
}

fn armed(gene: bool) -> BasicAi {
    let mut ai = BasicAi::new();
    ai.builders_cover_the_worked_backlog = true;
    ai.the_worked_backlog_gets_its_builder_first = true;
    ai.due_settler_holds_only_its_city = gene;
    ai
}

fn claim(ai: &BasicAi, game: &Game, cid: u32) -> Option<f64> {
    let n = game.player_city_ids(0).len();
    ai.worked_backlog_claim_turns(game, 0, cid, n, 0, 0, 2)
}

fn queue_settler(game: &mut Game, cid: u32) {
    game.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
}

#[test]
fn the_fixture_is_an_expanding_empire_with_a_backlog() {
    let (game, capital, second) = expanding();
    let ai = armed(false);
    for cid in [capital, second] {
        assert!(
            ai.settler_due(&game, 0, cid, 2, 0),
            "a Settler is due in {}",
            game.cities[&cid].name
        );
    }
    assert!(BasicAi::unimproved_worked_tiles(&game, 0) >= 4);
    assert!(
        BasicAi::unit_build_turns(&game, 0, capital, "settler")
            < BasicAi::unit_build_turns(&game, 0, second, "settler")
    );
    assert!(
        BasicAi::unit_build_turns(&game, 0, second, "builder")
            <= game.standard_duration(8) as f64,
        "the slower city still trains a Builder inside the cap"
    );
}

#[test]
fn off_the_due_settler_holds_every_city() {
    let (game, capital, second) = expanding();
    let ai = armed(false);
    assert_eq!(claim(&ai, &game, capital), None);
    assert_eq!(claim(&ai, &game, second), None);
    assert!(!ai.due_settler_spares_the_city(&game, 0, second, 2, 0));
}

#[test]
fn on_the_faster_settler_city_keeps_its_queue_and_the_other_trains_the_builder() {
    let (game, capital, second) = expanding();
    let ai = armed(true);
    assert_eq!(
        claim(&ai, &game, capital),
        None,
        "the fastest Settler city keeps its queue"
    );
    assert!(
        claim(&ai, &game, second).is_some(),
        "the slower city takes the backlog Builder"
    );
}

#[test]
fn a_city_training_the_settler_keeps_it_and_spares_the_rest() {
    let (mut game, capital, second) = expanding();
    queue_settler(&mut game, second);
    let ai = armed(true);
    assert!(!ai.due_settler_spares_the_city(&game, 0, second, 2, 0));
    assert!(
        ai.due_settler_spares_the_city(&game, 0, capital, 2, 0),
        "another city already trains the Settler"
    );
    assert!(claim(&ai, &game, capital).is_some());
}

#[test]
fn the_other_gates_still_hold() {
    let (mut game, capital, second) = expanding();
    let ai = armed(true);
    assert!(claim(&ai, &game, second).is_some(), "fixture: the slower city is asked");
    // A city attacked this turn keeps its queue whatever the Settler.
    game.cities.get_mut(&second).unwrap().last_attacked = game.turn.max(1);
    assert_eq!(claim(&ai, &game, second), None);
    // An empire of one city is never asked.
    assert_eq!(
        ai.worked_backlog_claim_turns(&game, 0, capital, 1, 0, 0, 1),
        None
    );
}

#[test]
fn the_gene_is_off_by_default() {
    assert!(!BasicAi::new().due_settler_holds_only_its_city);
    let (game, _capital, second) = expanding();
    assert!(!BasicAi::new().due_settler_spares_the_city(&game, 0, second, 2, 0));
}
