//! Which seats each of the three genes opens its rule to.

use super::*;
use crate::setup::BaseRuleset;

/// Ten majors without barbarians, the others at `difficulty`.
fn table(majors: usize, ruleset: BaseRuleset, difficulty: &str) -> Game {
    let mut options = crate::game::GameOptions::new(majors, 76, 48, 713_021, 250, 0);
    options.barbarians = false;
    options.base_ruleset = ruleset;
    let mut g = Game::new_with(options);
    g.difficulty = difficulty.to_string();
    g
}

fn with_all_three(mut ai: AdvancedAi) -> AdvancedAi {
    ai.enable_big_table_routes_meet_at_pingala();
    ai.enable_big_table_zones_pay_each_other();
    ai.enable_big_table_takes_the_colosseum();
    ai
}

/// The title for routes, the zones and the Colosseum, in this order.
fn plays(ai: &AdvancedAi, g: &Game) -> [bool; 3] {
    let offered = ["campus_buildings", "domestic_trade", "grants"].map(Name::new);
    let title = ai.hub_title(g, 0, "pingala", &offered);
    let mut board = g.clone();
    ai.lay_out_the_zones(&mut board, 0);
    [
        title.as_deref() == Some("domestic_trade"),
        board.zone_layout_for == Some(0),
        ai.wants_the_league_colosseum(g, 0),
    ]
}

#[test]
fn each_gene_opens_its_own_rule_where_rivals_have_a_bonus() {
    let g = table(10, BaseRuleset::Bbg, "emperor");
    let plain = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(plays(&plain, &g), [false; 3]);
    let mut one = plain.clone();
    one.enable_big_table_routes_meet_at_pingala();
    assert_eq!(plays(&one, &g), [true, false, false]);
    let mut one = plain.clone();
    one.enable_big_table_zones_pay_each_other();
    assert_eq!(plays(&one, &g), [false, true, false]);
    let mut one = plain.clone();
    one.enable_big_table_takes_the_colosseum();
    assert_eq!(plays(&one, &g), [false, false, true]);
    assert_eq!(plays(&with_all_three(plain), &g), [true; 3]);
}

#[test]
fn a_seat_on_religion_or_culture_and_a_smaller_table_keep_their_order() {
    let g = table(10, BaseRuleset::Bbg, "emperor");
    for (target, acts) in [
        (VictoryTarget::Domination, true),
        (VictoryTarget::Religion, false),
        (VictoryTarget::Culture, false),
    ] {
        let ai = with_all_three(AdvancedAi::targeting(target));
        assert_eq!(plays(&ai, &g), [acts; 3], "{target:?}");
    }
    let science = with_all_three(AdvancedAi::targeting(VictoryTarget::Science));
    let six = table(6, BaseRuleset::Bbg, "emperor");
    assert_eq!(plays(&science, &six), [false; 3]);
    let stock = table(10, BaseRuleset::Civ6, "emperor");
    assert_eq!(plays(&science, &stock), [false; 3]);
}
