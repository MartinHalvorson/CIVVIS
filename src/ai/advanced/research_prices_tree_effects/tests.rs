use super::*;

#[test]
fn research_prices_tree_effects_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "research-prices-tree-effects",
        |ai| ai.research_prices_tree_effects,
    );
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_research_prices_tree_effects();
    frozen.set_rival_rules_frozen();
    let g = Game::new_full(2, 24, 16, 42_143, 300, 0, false);
    assert_eq!(
        frozen.research_tree_effects_bonus(
            &g,
            0,
            &g.rules.civics["state_workforce"],
            GrandStrategy::Science
        ),
        0.0
    );
}

#[test]
fn governor_title_civics_and_steel_urban_defenses_earn_credit() {
    let mut g = Game::new_full(2, 24, 16, 42_143, 300, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .expect("settler");
    let _cap = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_research_prices_tree_effects();

    // State Workforce awards a Governor Title.
    let sw_off = off.civic_value(&g, 0, "state_workforce", GrandStrategy::Science);
    let sw_on = on.civic_value(&g, 0, "state_workforce", GrandStrategy::Science);
    assert!(
        sw_on > sw_off + 5.0,
        "State Workforce Governor Title should lift civic_value: off={sw_off}, on={sw_on}"
    );

    // Steel unlocks Urban Defenses for unwalled cities.
    let steel_off = off.tech_value(&g, 0, "steel", GrandStrategy::Science);
    let steel_on = on.tech_value(&g, 0, "steel", GrandStrategy::Science);
    assert!(
        steel_on > steel_off + 0.5,
        "Steel Urban Defenses should lift tech_value: off={steel_off}, on={steel_on}"
    );
}
