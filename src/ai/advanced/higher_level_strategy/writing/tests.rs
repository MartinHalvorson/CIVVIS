use super::*;
use crate::ai::advanced::VictoryTarget;
use crate::game::HostResearchQuote;
use std::collections::BTreeMap;
use std::sync::Arc;

fn opening() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(2, 32, 22, 610_038_860, 250, 0, false);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.found_city_for(0, (5, 5), None);
    g.found_city_for(0, (19, 5), None);
    g.players[0].techs.insert(crate::name!("pottery"));
    g.host_research_quotes = Arc::new(BTreeMap::from([(
        0,
        BTreeMap::from([(
            crate::name!("writing"),
            HostResearchQuote {
                cost: Some(20.0),
                progress: Some(9.0),
            },
        )]),
    )]));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_writing_before_the_luxury();
    (g, ai)
}

#[test]
fn compare_remaining_science_with_both_the_budget_and_the_mill_path() {
    let (g, ai) = opening();
    assert!(ai.writing_before_mills(&g, 0, 5.5, 116.0));
    assert!(!ai.writing_before_mills(&g, 0, 5.0, 116.0));
    assert!(!ai.writing_before_mills(&g, 0, 7.5, 11.0));
    assert!(!ai.writing_before_mills(&g, 0, 7.5, 5.0));
}

#[test]
fn writing_must_be_a_legal_standing_priority() {
    let (mut g, mut ai) = opening();
    ai.disable_science_writing_before_the_luxury();
    assert!(!ai.writing_before_mills(&g, 0, 10.0, 90.0));
    ai.enable_science_writing_before_the_luxury();
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_science_writing_before_the_luxury();
    assert!(!culture.writing_before_mills(&g, 0, 10.0, 90.0));
    g.players[0].techs.remove(&crate::name!("pottery"));
    assert!(!ai.writing_before_mills(&g, 0, 10.0, 90.0));
    g.players[0]
        .techs
        .extend([crate::name!("pottery"), crate::name!("writing")]);
    assert!(!ai.writing_before_mills(&g, 0, 10.0, 90.0));
}
