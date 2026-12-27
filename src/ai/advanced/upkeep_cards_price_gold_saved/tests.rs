use super::*;
use crate::game::Game;

fn upkeep_board() -> Game {
    let mut g = Game::new_full(2, 24, 16, 7101, 200, 0, false);
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("player 0 starts with settler");
    let cid = g.found_city_for(0, settler, None);
    let pos = g.cities[&cid].pos;
    g.players[0].civics.insert(crate::name!("state_workforce"));
    g.players[0].civics.insert(crate::name!("mobilization"));
    g.players[0].gold = 600.0;
    g.players[0].gold_per_turn = -35.0;
    for _ in 0..15 {
        g.spawn_unit("infantry", 0, pos);
    }
    g
}

#[test]
fn off_by_default_and_frozen_parity() {
    let g = upkeep_board();
    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!off.upkeep_cards_price_gold_saved);
    assert_eq!(off.priced_upkeep_policy(&g, 0), None);

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_upkeep_cards_price_gold_saved();
    frozen.rival_rules_frozen = true;
    assert_eq!(frozen.priced_upkeep_policy(&g, 0), None);
}

#[test]
fn prices_levee_en_masse_before_bankruptcy_collapse() {
    let g = upkeep_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_upkeep_cards_price_gold_saved();
    let pick = ai.priced_upkeep_policy(&g, 0);
    assert!(
        matches!(pick, Some(("levee_en_masse", saved)) if saved >= 28.0),
        "expected levee_en_masse with >= 28 GPT saved, got {pick:?}"
    );
}
