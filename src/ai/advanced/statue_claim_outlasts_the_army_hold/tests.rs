use super::super::near_rival_deterrence::DETERRENCE_NEAR_TILES;
use super::*;
use crate::ai::advanced::tests::strategic_wonder_fixture;

/// The Mahabodhi Temple (a Diplomatic-point wonder) nearly built in a
/// Diplomatic seat's city, and a met major at peace with a city within the
/// deterrent's radius. Returns the game, the city and the wonder.
fn board() -> (Game, u32, Item) {
    let (mut game, city) = strategic_wonder_fixture(6_401, "mahabodhi_temple");
    let item = game
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == "mahabodhi_temple"))
        .expect("fixture: the Mahabodhi Temple is producible");
    let cost = game.item_cost_for_city(0, city, &item);
    let key = Game::item_progress_key(&item);
    game.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(key, cost * 0.95);
    let home = game.cities[&city].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=DETERRENCE_NEAR_TILES).contains(&game.wdist(**pos, home))
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && tile.owner_city.is_none()
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    game.place_city(1, sites[0], None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    (game, city, item)
}

fn power(game: &mut Game, pid: usize, value: f64) {
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplo_seat_wonder_claim();
    if gene {
        ai.enable_statue_claim_outlasts_the_army_hold();
    }
    ai
}

/// The gate itself: no hold, always; a hold, only the outgrown-army one with
/// the gene on, the Diplomatic victory on and a seat a Statue claim serves.
#[test]
fn only_the_outgrown_army_hold_is_passed() {
    let (game, _, _) = board();
    assert!(game.victory_conditions.diplomatic, "fixture: Diplomatic on");
    let off = seat(false);
    let on = seat(true);
    for ai in [&off, &on] {
        assert!(ai.statue_claims_run(&game, false, false));
    }
    assert!(!off.statue_claims_run(&game, true, true));
    assert!(on.statue_claims_run(&game, true, true));
    // A threatening war's hold (not the outgrown one) holds them either way.
    assert!(!off.statue_claims_run(&game, true, false));
    assert!(!on.statue_claims_run(&game, true, false));

    // Diplomatic victory off: held, as with the gene off.
    let mut no_diplo = game.clone();
    no_diplo.victory_conditions.diplomatic = false;
    assert!(!on.statue_claims_run(&no_diplo, true, true));
    assert!(on.statue_claims_run(&no_diplo, false, false));

    // A seat neither Statue claim serves (a Domination seat): held.
    let mut conquest = AdvancedAi::targeting(VictoryTarget::Domination);
    conquest.enable_diplo_seat_wonder_claim();
    conquest.enable_statue_claim_outlasts_the_army_hold();
    assert!(!conquest.statue_claims_run(&game, true, true));
}
