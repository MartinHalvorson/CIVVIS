use super::*;
use crate::game::Game;

fn test_plan(g: &Game, strategy: GrandStrategy) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    }
}

fn upgrade_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 5151, 200, 0, false);
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("player 0 starts with settler");
    let cid = g.found_city_for(0, settler, None);
    let pos = g.cities[&cid].pos;

    for tech in [
        "engineering",
        "military_engineering",
        "gunpowder",
        "metal_casting",
        "stirrups",
    ] {
        if g.rules.techs.contains_key(tech) {
            g.players[0].techs.insert(Name::new(tech));
        }
    }
    g.players[0].gold = 1_500.0;
    g.players[0].gold_per_turn = 60.0;
    g.players[0]
        .strategic_resources
        .insert(crate::name!("niter"), 40.0);

    let cat_id = g.spawn_unit("catapult", 0, pos);
    (g, cid, cat_id)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (mut g, _, cat_id) = upgrade_board();
    let plan = test_plan(&g, GrandStrategy::Culture);

    let off = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(!off.upgrades_modernize_siege_naval_air_and_vets);
    off.modernize_siege_naval_air_and_vets(&mut g, 0, &plan);
    assert_eq!(g.units[&cat_id].kind, "catapult");

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Culture);
    frozen.enable_upgrades_modernize_siege_naval_air_and_vets();
    frozen.rival_rules_frozen = true;
    frozen.modernize_siege_naval_air_and_vets(&mut g, 0, &plan);
    assert_eq!(g.units[&cat_id].kind, "catapult");
}

#[test]
fn upgrades_siege_unit_on_non_science_lane() {
    let (mut g, _, cat_id) = upgrade_board();
    let plan = test_plan(&g, GrandStrategy::Culture);
    assert!(
        g.unit_gold_upgrade_offer(0, cat_id).is_some(),
        "catapult must have a legal gold upgrade offer"
    );

    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_upgrades_modernize_siege_naval_air_and_vets();
    ai.modernize_siege_naval_air_and_vets(&mut g, 0, &plan);

    assert_ne!(
        g.units[&cat_id].kind, "catapult",
        "enabled gene must modernize siege unit even on Culture lane"
    );
}
