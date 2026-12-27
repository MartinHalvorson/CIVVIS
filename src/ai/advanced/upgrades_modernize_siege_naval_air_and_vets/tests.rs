use super::*;
use crate::game::Game;
use crate::setup::{GameSpeed, MapSize, VictoryConditions};

fn upgrade_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(
        5151,
        2,
        MapSize::Tiny,
        GameSpeed::Online,
        VictoryConditions::all(),
    );
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("player 0 starts with settler");
    let cid = g.found_city_for(0, settler, None).expect("found city");
    let pos = g.cities[&cid].pos;

    // Unlock Bombard so Catapult -> Bombard (or Trebuchet) is a legal upgrade.
    for tech in [
        "engineering",
        "military_engineering",
        "gunpowder",
        "metal_casting",
        "stirrups",
    ] {
        if g.rules.techs.contains_key(tech) {
            g.players[0].techs.insert(crate::name!(tech));
        }
    }
    g.players[0].gold = 1_500.0;
    g.players[0].gold_per_turn = 60.0;
    if let Some(stock) = g.players[0]
        .strategic_resources
        .get_mut(&crate::name!("niter"))
    {
        *stock = 40.0;
    } else {
        g.players[0]
            .strategic_resources
            .insert(crate::name!("niter"), 40.0);
    }

    let cat_id = g.spawn_unit(0, "catapult", pos);
    (g, cid, cat_id)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (mut g, _, cat_id) = upgrade_board();
    let plan = StrategicPlan::default();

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
    let plan = StrategicPlan::default();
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
