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

/// EXPERIMENT: see `advanced/league_republic.rs`.
#[test]
fn by_coin_the_republic_follows_once_the_first_plaza_building_is_begun() {
    let mut g = board(BaseRuleset::Bbg, false);
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let was = "classical_republic";
    let settler = (g.player_unit_ids(0).into_iter())
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    let at = g.units[&settler].pos;
    let city = g.found_city_for(0, at, None);
    ai.strategic_government(&mut g, 0, GrandStrategy::Science);
    assert_eq!(g.players[0].government.as_deref(), Some("autocracy"));
    (g.players[0].counters).insert("exp_republic".to_string(), 1);
    assert_eq!(choice(&g, &ai, was).as_deref(), Some("autocracy"));
    let district = crate::game::Item::District {
        district: crate::name!("government_plaza"),
        pos: g.nbrs(at)[0],
    };
    g.cities.get_mut(&city).unwrap().queue = vec![district];
    assert_eq!(choice(&g, &ai, was).as_deref(), Some("autocracy"));
    let building = crate::game::Item::Building {
        building: crate::name!("ancestral_hall"),
    };
    g.cities.get_mut(&city).unwrap().queue = vec![building];
    assert_eq!(choice(&g, &ai, was).as_deref(), Some("classical_republic"));
    g.players[0].counters.remove("exp_republic");
    assert_eq!(choice(&g, &ai, was).as_deref(), Some("autocracy"));
}
