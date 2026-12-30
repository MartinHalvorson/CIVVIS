use super::*;
use crate::setup::BaseRuleset;

fn board(ruleset: BaseRuleset, barbarians: bool) -> Game {
    let mut options = crate::game::GameOptions::new(6, 76, 48, 713_017, 250, 0);
    options.barbarians = barbarians;
    options.base_ruleset = ruleset;
    let mut g = Game::new_with(options);
    g.players[0]
        .civics
        .insert(crate::name!("political_philosophy"));
    g
}

fn choice(g: &Game, ai: &AdvancedAi, was: &str) -> Option<String> {
    ai.league_autocracy_choice(g, 0, GrandStrategy::Expansion, Some(was.to_string()))
}

#[test]
fn the_league_pays_monuments_so_autocracy_comes_first() {
    let g = board(BaseRuleset::Bbg, false);
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    for was in ["classical_republic", "oligarchy"] {
        assert_eq!(choice(&g, &ai, was).as_deref(), Some("autocracy"));
    }
    // A government with more policy slots is never given up for it.
    for was in ["monarchy", "merchant_republic", "theocracy", "chiefdom"] {
        assert_eq!(choice(&g, &ai, was).as_deref(), Some(was));
    }
}

#[test]
fn stock_rules_a_locked_civic_and_barbarians_keep_the_old_choice() {
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let was = "classical_republic";
    let stock = board(BaseRuleset::Civ6, false);
    assert_eq!(choice(&stock, &ai, was).as_deref(), Some(was));
    let barbarians = board(BaseRuleset::Bbg, true);
    assert_eq!(choice(&barbarians, &ai, was).as_deref(), Some(was));
    let mut locked = board(BaseRuleset::Bbg, false);
    locked.players[0]
        .civics
        .remove(&crate::name!("political_philosophy"));
    assert_eq!(choice(&locked, &ai, was).as_deref(), Some(was));
}

#[test]
fn the_seat_adopts_autocracy_when_political_philosophy_lands() {
    let mut g = board(BaseRuleset::Bbg, false);
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.strategic_government(&mut g, 0, GrandStrategy::Culture);
    assert_eq!(g.players[0].government.as_deref(), Some("autocracy"));
}

#[test]
fn a_religion_seat_keeps_the_republic_unless_it_already_changed() {
    let mut g = board(BaseRuleset::Bbg, false);
    let was = "classical_republic";
    let religion = AdvancedAi::targeting(VictoryTarget::Religion);
    assert_eq!(choice(&g, &religion, was).as_deref(), Some(was));
    let adaptive = AdvancedAi::new();
    let turned = |g: &Game| {
        adaptive.league_autocracy_choice(g, 0, GrandStrategy::Religion, Some(was.to_string()))
    };
    assert_eq!(turned(&g).as_deref(), Some(was));
    // One that ran Autocracy before it turned to Religion does not go back.
    g.players[0].government = Some("autocracy".into());
    assert_eq!(turned(&g).as_deref(), Some("autocracy"));
}
