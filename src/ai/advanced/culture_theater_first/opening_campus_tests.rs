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
