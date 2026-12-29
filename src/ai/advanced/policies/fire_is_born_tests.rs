//! The usual Diplomacy opening can seat both city-state Governors.
use super::*;
use crate::game::GameOptions;
use crate::setup::BaseRuleset;

#[cfg(any())]
fn the_owl_sends_his_emissary_first_and_appoints_amani_as_well() {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        randomize_civs: true,
        civs: vec!["LEADER_LIME_TEO_OWL".into(), "LEADER_TRAJAN".into()],
        barbarians: false,
        ..GameOptions::new(2, 40, 24, 42452, 250, 2)
    });
    for pid in [0, 1] {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
    }
    g.current = 0;
    g.turn = 50;
    for minor in [2, 3] {
        let cid = g.player_city_ids(minor)[0];
        let pos = g.cities[&cid].pos;
        g.players[0].met.insert(minor);
        g.players[0].explored.insert(pos);
        g.players[0].envoys.push((minor, 2));
        g.players[1].envoys.push((minor, 3));
    }
    let ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Diplomacy,
        desired_cities: 4,
        target_player: None,
        threatened_city: None,
        target_city: None,
        assessed_turn: g.turn,
    };
    let give = |board: &mut Game, count| {
        board.players[0]
            .counters
            .insert("district_governor_titles".into(), count);
        ai.strategic_governors(board, 0, &plan);
    };
    let mut ordinary = g.clone();
    ordinary.players[0].civ = "Rome".into();
    give(&mut ordinary, 1);
    assert!(ordinary.players[0].governor_roster.contains_key("amani"));
    give(&mut g, 1);
    let first = g.players[0].governor_roster["fire_is_born"].city.unwrap();
    assert!(g.players[g.cities[&first].owner].is_city_state());
    give(&mut g, 4);
    let roster = &g.players[0].governor_roster;
    assert!(roster["fire_is_born"].promotions.contains("waka_outpost"));
    assert!(roster["fire_is_born"]
        .promotions
        .contains("peten_expedition"));
    let second = roster["amani"].city.unwrap();
    assert_ne!(first, second);
    assert!(g.players[g.cities[&second].owner].is_city_state());
}
