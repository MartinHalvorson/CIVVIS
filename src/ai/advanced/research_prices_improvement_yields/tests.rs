use super::*;

#[test]
fn research_prices_improvement_yields_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "research-prices-improvement-yields",
        |ai| ai.research_prices_improvement_yields,
    );
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_research_prices_improvement_yields();
    frozen.set_rival_rules_frozen();
    let g = Game::new_full(2, 24, 16, 42_142, 300, 0, false);
    assert_eq!(
        frozen.research_improvement_yield_bonus(
            &g,
            0,
            &g.rules.techs["apprenticeship"],
            GrandStrategy::Science
        ),
        0.0
    );
}

#[test]
fn mines_lift_apprenticeship_and_industrialization_tech_value() {
    let mut g = Game::new_full(2, 24, 16, 42_142, 300, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .expect("settler");
    let cap = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);

    let tiles: Vec<Pos> = g.cities[&cap]
        .owned_tiles
        .iter()
        .copied()
        .filter(|pos| *pos != g.cities[&cap].pos)
        .take(5)
        .collect();
    for pos in tiles {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.improvement = Some(crate::name!("mine"));
        tile.pillaged = false;
    }

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_research_prices_improvement_yields();

    let app_off = off.tech_value(&g, 0, "apprenticeship", GrandStrategy::Science);
    let app_on = on.tech_value(&g, 0, "apprenticeship", GrandStrategy::Science);
    assert!(
        app_on > app_off + 2.0,
        "5 Mines should lift Apprenticeship tech_value: off={app_off}, on={app_on}"
    );

    let ind_off = off.tech_value(&g, 0, "industrialization", GrandStrategy::Science);
    let ind_on = on.tech_value(&g, 0, "industrialization", GrandStrategy::Science);
    assert!(
        ind_on > ind_off + 1.5,
        "5 Mines should lift Industrialization tech_value: off={ind_off}, on={ind_on}"
    );
}
