//! Who gets the titles of a seat at war.

use super::*;
use crate::setup::BaseRuleset;

fn table(majors: usize, ruleset: BaseRuleset) -> Game {
    let mut options = crate::game::GameOptions::new(majors, 76, 48, 713_022, 250, 0);
    options.barbarians = false;
    options.base_ruleset = ruleset;
    Game::new_with(options)
}

fn first(target: VictoryTarget, on: bool, g: &Game, plan: GrandStrategy) -> &'static str {
    let mut ai = AdvancedAi::targeting(target);
    if on {
        ai.enable_titles_follow_the_plan_through_war();
    }
    AdvancedAi::governor_priority(g, ai.governor_title_strategy(g, 0, plan))[0]
}

#[test]
fn a_war_no_longer_puts_victor_first() {
    let g = table(10, BaseRuleset::Bbg);
    for plan in [GrandStrategy::Recovery, GrandStrategy::Conquest] {
        for (target, governor) in [
            (VictoryTarget::Science, "pingala"),
            (VictoryTarget::Domination, "pingala"),
            (VictoryTarget::Culture, "moksha"),
            (VictoryTarget::Religion, "moksha"),
        ] {
            assert_eq!(first(target, false, &g, plan), "victor", "{target:?}");
            assert_eq!(first(target, true, &g, plan), governor, "{target:?}");
        }
    }
}

#[test]
fn a_plan_at_peace_a_small_table_and_other_rules_keep_their_order() {
    let g = table(10, BaseRuleset::Bbg);
    for plan in [GrandStrategy::Expansion, GrandStrategy::Science] {
        let of = |on| first(VictoryTarget::Science, on, &g, plan);
        assert_eq!(of(true), of(false));
    }
    for other in [table(4, BaseRuleset::Bbg), table(10, BaseRuleset::Civ6)] {
        let war = GrandStrategy::Recovery;
        assert_eq!(first(VictoryTarget::Science, true, &other, war), "victor");
    }
}
