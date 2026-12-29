//! A conquest plan can appoint and train Ibrahim only for Kanuni.
use super::*;
use crate::game::GameOptions;
use crate::setup::BaseRuleset;

#[cfg(any())]
fn only_kanuni_takes_the_two_district_assault_titles() {
    for (leader, eligible) in [("LEADER_SULEIMAN", true), ("LEADER_SULEIMAN_ALT", false)] {
        let mut g = Game::new_with(GameOptions {
            base_ruleset: BaseRuleset::CplPractice,
            randomize_civs: true,
            civs: vec![leader.into(), "LEADER_TRAJAN".into()],
            barbarians: false,
            ..GameOptions::new(2, 40, 24, 42452, 250, 0)
        });
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        g.found_city_for(0, g.units[&settler].pos, None);
        g.remove_unit(settler);
        g.current = 0;
        g.turn = 50;
        assert_eq!(g.may_have_governor(0, crate::name!("ibrahim")), eligible);
        g.players[0]
            .counters
            .insert("district_governor_titles".into(), 3);
        let ai = AdvancedAi::targeting(VictoryTarget::Score);
        ai.strategic_governors(
            &mut g,
            0,
            &StrategicPlan {
                strategy: GrandStrategy::Conquest,
                desired_cities: 4,
                target_player: Some(1),
                threatened_city: None,
                target_city: None,
                assessed_turn: 50,
            },
        );
        let roster = &g.players[0].governor_roster;
        assert_eq!(roster.contains_key("ibrahim"), eligible);
        if eligible {
            assert!(roster["ibrahim"].promotions.contains("serasker"));
            assert!(roster["ibrahim"].promotions.contains("capou_agha"));
        }
    }
}
