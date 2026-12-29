use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

#[cfg(any())]
fn losing_war_skips_expansion_is_opt_in() {
    opt_in_off_in_both_controllers("losing-war-skips-expansion", |ai| {
        ai.losing_war_skips_expansion
    });
}

#[cfg(any())]
fn only_expansion_in_a_losing_major_war_is_replaced() {
    use GrandStrategy::*;
    assert!(expansion_in_a_losing_war(Expansion, true, 120.0, 411.0));
    // At peace, or in our own raid, Expansion stands.
    assert!(!expansion_in_a_losing_war(Expansion, false, 120.0, 411.0));
    // Within four fifths of the opponent, Expansion stands.
    assert!(!expansion_in_a_losing_war(Expansion, true, 166.0, 173.0));
    assert!(!expansion_in_a_losing_war(Expansion, true, 100.0, 125.0));
    // Every other lane the stale bound releases to is untouched.
    for other in [Science, Culture, Conquest, Religion, Recovery] {
        assert!(!expansion_in_a_losing_war(other, true, 120.0, 411.0));
    }
}

/// Two empires at war, ours far weaker, the rival's army at home so no city
/// of ours reads threatened: only the power gap can put the plan in Recovery.
fn outgunned_at_war() -> Game {
    let mut game = Game::new_full(2, 24, 16, 5_150, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .expect("a starting settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let rival_settler = game
        .player_unit_ids(1)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .expect("a rival settler");
    game.found_city_for(1, game.units[&rival_settler].pos, None);
    let rival_home = game.cities[&game.player_city_ids(1)[0]].pos;
    for position in game.wdisk(rival_home, 3) {
        if game.unit_ids_at(position).is_empty() && !game.rules.is_water(&game.map.tiles[&position])
        {
            game.spawn_test_unit("swordsman", 1, position);
        }
    }
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    game
}

fn stale_war_ai(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.bounded_recovery = true;
    ai.major_war_since = Some(0);
    ai.losing_war_skips_expansion = gene;
    // The reviewed seats followed an assigned lane (000650Z Science); the
    // lane's first half is what reads Expansion. A Science seat also never
    // takes the power-gap arm, so stale or not this is the flip. (In a
    // two-empire world a Domination seat reads the finishing capital first.)
    ai.victory_target = Some(VictoryTarget::Science);
    ai
}

/// The reviewed flip: a war past the stale bound, outgunned, no city
/// threatened. Shipped, the plan leaves Recovery for Expansion; with the gene
/// it holds Recovery. At peace the gene changes nothing.
#[cfg(any())]
fn a_stale_losing_war_holds_recovery_instead_of_expanding() {
    let mut game = outgunned_at_war();
    game.turn = 30;
    assert!(
        game.military_power(0) * 2.0 < game.military_power(1),
        "the fixture must be a losing war"
    );
    let shipped = stale_war_ai(false).assess(&game, 0);
    assert!(
        shipped.threatened_city.is_none(),
        "no live threat this turn"
    );
    assert_eq!(
        shipped.strategy,
        GrandStrategy::Expansion,
        "shipped, a stale losing war hands the plan to Expansion (the flip)"
    );

    let held = stale_war_ai(true).assess(&game, 0);
    assert_eq!(held.strategy, GrandStrategy::Recovery);

    // At peace the same empire expands exactly as shipped.
    game.at_war.clear();
    let peace_off = stale_war_ai(false).assess(&game, 0);
    let peace_on = stale_war_ai(true).assess(&game, 0);
    assert_eq!(peace_on.strategy, peace_off.strategy);
}
