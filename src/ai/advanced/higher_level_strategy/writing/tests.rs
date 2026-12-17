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
    (g, ai)
}
