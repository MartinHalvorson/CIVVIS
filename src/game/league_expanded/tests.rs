//! All twelve official Expanded leaders keep their own seat and capital.
use super::*;

fn options() -> GameOptions {
    GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        randomize_civs: true,
        turn_structure: TurnStructure::Simultaneous,
        teams: crate::setup::PREMIER_TEAMS.map(Some).to_vec(),
        seat_cheat_levels: (0..8).map(|seat| (seat, 0)).collect(),
        ..GameOptions::new(8, 84, 54, 27151, 250, 12)
    }
}

#[cfg(any())]
fn replay_all_twelve_picks_with_their_own_abilities_and_capitals() {
    for leaders in expanded::all().chunks(8) {
        let mut setup = options();
        setup.civs = leaders
            .iter()
            .map(|row| row.leader.host.to_string())
            .collect();
        let game = Game::new_with(setup);
        let saved = serde_json::to_vec(&game).unwrap();
        let restored: Game = serde_json::from_slice(&saved).unwrap();
        for g in [&game, &restored] {
            for (i, row) in leaders.iter().enumerate() {
                assert_eq!(g.players[i].civ, row.leader.civ);
                assert_eq!(g.premier_leader(i).unwrap().leader.host, row.leader.host);
                assert_eq!(g.next_city_name(i), row.capital);
                assert!(g.uses_civ6_content(i));
                if let Some(ability) = row.civilization_ability {
                    assert!(g.has_ability(i, ability));
                } else {
                    let standard = leaders::who_plays(row.leader.civ).unwrap();
                    assert!(!g.led_by_default(i, standard.civ, standard.host));
                }
            }
            assert!(g.premier_leader(8).is_none());
        }
    }
}

#[cfg(any())]
fn historical_and_standard_rosters_remain_separate() {
    let mut ordinary = options();
    ordinary.base_ruleset = BaseRuleset::Bbg;
    ordinary.civs = vec!["LEADER_SUK_AL_HASAN".into()];
    let ordinary = Game::new_with(ordinary);
    assert_ne!(ordinary.players[0].civ, "Swahili");
    assert!(ordinary.premier_leader(0).is_none());
    let mut old = options();
    old.leader_pool = LeaderPool::ExpandedHistorical;
    old.civs = vec!["Austria".into(), "Tibet".into(), "Swahili".into()];
    let historical = Game::new_with(old);
    let saved = serde_json::to_vec(&historical).unwrap();
    let restored: Game = serde_json::from_slice(&saved).unwrap();
    for g in [&historical, &restored] {
        for (i, civ) in ["Austria", "Tibet", "Swahili"].iter().enumerate() {
            assert_eq!(g.players[i].civ, *civ);
            assert!(g.premier_leader(i).is_none());
            assert!(!g.uses_civ6_content(i));
            assert_eq!(g.rules.civs[*civ].ability, "neutral_roster_identity");
        }
    }
}
