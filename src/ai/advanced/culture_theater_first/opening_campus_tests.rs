//! Only a competitive first Campus may take an additional Theater's slot.

use super::*;

fn opening() -> (Game, Vec<u32>, AdvancedAi) {
    let (mut game, ids) = theater_less_empire();
    game.victory_conditions.culture = true;
    crate::game::install_test_district(&mut game, ids[0], "theater_square");
    let mut ai = seat(VictoryTarget::Culture, true);
    ai.enable_campus_claims_the_free_slot_2();
    (game, ids, ai)
}

fn quote(game: &mut Game, cid: u32, campus_turns: Option<f64>) -> Item {
    let campus = BasicAi::first_campus_item(game, 0, cid).unwrap();
    let theater = BasicAi::first_theater_item(game, 0, cid).unwrap();
    let entries = [(&campus, campus_turns), (&theater, Some(6.0))]
        .into_iter()
        .map(|(item, turns)| {
            (
                Game::production_block_key(item),
                crate::game::HostMenuEntry {
                    cost: Some(85.0),
                    turns,
                },
            )
        })
        .collect();
    Arc::make_mut(&mut game.host_buildable).insert(cid, entries);
    theater
}

fn run_pass(ai: &AdvancedAi, game: &mut Game) {
    let mut plan = ai.assess(game, 0);
    plan.threatened_city = None;
    plan.rush = false;
    ai.claim_culture_theaters(game, 0, &plan);
}

fn campus_heads(game: &Game) -> Vec<u32> {
    game.player_city_ids(0)
        .into_iter()
        .filter(|cid| {
            matches!(game.cities[cid].queue.first(), Some(Item::District { district, .. })
                 if game.district_family(*district) == "campus")
        })
        .collect()
}

#[cfg(any())]
fn a_routine_monument_cannot_undo_the_opening_campus_in_the_same_pass() {
    let (mut game, ids, mut ai) = opening();
    ai.enable_culture_seat_monuments();
    for &cid in &ids[1..] {
        let monument = BasicAi::civ_building(&game, 0, cid, "monument").unwrap();
        quote(&mut game, cid, Some(6.0));
        Arc::make_mut(&mut game.host_buildable)
            .get_mut(&cid)
            .unwrap()
            .insert(
                Game::production_block_key(&monument),
                crate::game::HostMenuEntry {
                    cost: Some(30.0),
                    turns: Some(4.0),
                },
            );
    }
    run_pass(&ai, &mut game);
    let first = campus_heads(&game);
    assert_eq!(first.len(), 1);
    let cid = first[0];
    let mut plan = ai.assess(&game, 0);
    plan.threatened_city = None;
    plan.rush = false;
    assert!(ai.culture_monument_item(&game, 0, cid, &plan).is_some());
    ai.claim_culture_monuments(&mut game, 0, &plan);
    assert_eq!(campus_heads(&game), first);
    game.players[0].techs.insert(crate::name!("flight"));
    assert!(!ai.culture_theater_holds(&game, 0, cid, &plan, &game.cities[&cid].queue[0]));
}

#[cfg(any())]
fn one_first_campus_survives_the_next_theater_pass() {
    let (mut game, ids, ai) = opening();
    for &cid in &ids[1..] {
        quote(&mut game, cid, Some(6.0));
    }
    run_pass(&ai, &mut game);
    let first = campus_heads(&game);
    assert_eq!(first.len(), 1);
    assert!(ids[1..].contains(&first[0]));
    assert_eq!(
        ids[1..]
            .iter()
            .filter(|cid| is_theater(&game, game.cities[cid].queue.first()))
            .count(),
        1
    );
    game.turn += 1;
    run_pass(&ai, &mut game);
    assert_eq!(campus_heads(&game), first);
}

#[cfg(any())]
fn the_first_theater_and_protected_production_keep_their_place() {
    let (mut none, ids) = theater_less_empire();
    let mut ai = seat(VictoryTarget::Culture, true);
    ai.enable_campus_claims_the_free_slot_2();
    run_pass(&ai, &mut none);
    assert!(campus_heads(&none).is_empty());
    assert!(ids
        .iter()
        .all(|cid| is_theater(&none, none.cities[cid].queue.first())));

    let (mut game, ids, ai) = opening();
    game.cities.get_mut(&ids[1]).unwrap().queue = vec![unit("settler")];
    quote(&mut game, ids[2], Some(5.0));
    run_pass(&ai, &mut game);
    assert_eq!(game.cities[&ids[1]].queue.first(), Some(&unit("settler")));
    assert_eq!(campus_heads(&game), vec![ids[2]]);
}

#[cfg(any())]
fn a_slow_unquoted_or_unneeded_campus_never_replaces_the_theater() {
    for case in [
        "slower",
        "no quote",
        "paid Theater",
        "Campus built",
        "Flight",
        "Campus claim off",
    ] {
        let (mut game, ids, mut ai) = opening();
        let cid = ids[1];
        let turns = match case {
            "slower" => Some(7.0),
            "no quote" => None,
            _ => Some(5.0),
        };
        let theater = quote(&mut game, cid, turns);
        game.cities.get_mut(&ids[2]).unwrap().queue = vec![unit("settler")];
        match case {
            "paid Theater" => {
                game.replace_host_saved_work(
                    [(cid, [(Game::item_progress_key(&theater), 5.0)].into())].into(),
                );
            }
            "Campus built" => {
                crate::game::install_test_district(&mut game, ids[2], "campus");
            }
            "Flight" => {
                game.players[0].techs.insert(crate::name!("flight"));
            }
            "Campus claim off" => {
                ai.campus_claims_the_free_slot = false;
                ai.campus_claims_the_free_slot_2 = false;
            }
            _ => {}
        }
        run_pass(&ai, &mut game);
        assert!(is_theater(&game, game.cities[&cid].queue.first()), "{case}");
    }
}
