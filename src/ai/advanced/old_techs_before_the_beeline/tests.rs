use super::*;
use crate::name;

/// Two founded empires at turn 110 in world era `era`; ours knows Mining and
/// Bronze Working (Iron Working is one step away) and fields no soldier but
/// the `army` it is given, placed beside its capital.
fn board(era: usize, army: &[&str]) -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(2, 30, 20, 110_211_000, 300, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
    }
    g.current = 0;
    g.turn = 110;
    g.world_era = era;
    g.record_contact(0, 1);
    for tech in ["mining", "bronze_working"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let soldiers: Vec<u32> = g
        .player_unit_ids(0)
        .into_iter()
        .filter(|id| g.rules.units[g.units[id].kind].class == "military")
        .collect();
    for id in soldiers {
        g.remove_unit(id);
    }
    let capital = g.cities[&g.player_city_ids(0)[0]].pos;
    for (i, kind) in army.iter().enumerate() {
        g.spawn_unit(
            kind,
            0,
            (capital.0 + 1 + i as i32 % 2, capital.1 + i as i32 / 2),
        );
    }
    let ai = AdvancedAi::new();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan)
}

#[test]
fn recon_units_do_not_pull_research() {
    let (g, _, _) = board(3, &["scout", "scout", "scout"]);
    assert!(
        AdvancedAi::overdue_army_upgrade_tech(&g, 0).is_none(),
        "Scouts upgrade on the explorers' schedule"
    );
}

#[test]
fn the_unit_count_picks_between_two_locked_upgrades() {
    let (g, _, _) = board(3, &["archer", "warrior", "warrior"]);
    let pick = AdvancedAi::overdue_army_upgrade_tech(&g, 0).expect("both are overdue");
    assert_eq!(
        pick.tech,
        name!("iron_working"),
        "two Warriors outvote one Archer"
    );
}
