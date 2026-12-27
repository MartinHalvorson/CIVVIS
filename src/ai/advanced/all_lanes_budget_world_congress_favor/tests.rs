use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;

#[test]
fn all_lanes_budget_congress_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("all-lanes-budget-world-congress-favor", |ai| {
        ai.all_lanes_budget_world_congress_favor
    });
}

#[test]
fn science_seat_activates_budgeted_congress_while_off_and_frozen_stay_unchanged() {
    let mut g = Game::new_full(4, 24, 16, 82_101, 250, 0, false);
    g.victory_conditions.diplomatic = true;

    let stock = AdvancedAi::targeting(VictoryTarget::Science);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_all_lanes_budget_world_congress_favor();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    assert!(!stock.diplomat_budgets_congress_active(&g, GrandStrategy::Science));
    assert!(!frozen.diplomat_budgets_congress_active(&g, GrandStrategy::Science));
    assert!(ai.diplomat_budgets_congress_active(&g, GrandStrategy::Science));

    // When Diplomatic Victory is disabled, the gene stays quiet.
    g.victory_conditions.diplomatic = false;
    assert!(!ai.diplomat_budgets_congress_active(&g, GrandStrategy::Science));
}
