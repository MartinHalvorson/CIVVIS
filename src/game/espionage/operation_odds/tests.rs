//! Host mission offers and the roll thresholds behind them.

use super::{success, AT_LEAST};
use crate::game::{Game, Item, SpyMission};

#[test]
fn the_roll_table_counts_all_three_dice_and_recovers_the_observed_offers() {
    for (i, &ways) in AT_LEAST.iter().enumerate() {
        let mut counted = 0;
        for a in 1..=6 {
            for b in 1..=6 {
                for c in 1..=6 {
                    counted += u32::from(a + b + c >= i + 7);
                }
            }
        }
        assert_eq!(ways, counted);
    }
    // Every distinct risky success quote on the T11 Deity spy menus.
    for (level, ticks) in (-3..=6).zip([11, 22, 40, 65, 95, 127, 160, 189, 214, 231]) {
        assert_eq!(success(15, level), f64::from(ticks) / 256.0);
    }
    assert_eq!(success(16, -8), 11.0 / 256.0);
    assert_eq!(success(13, 9), 231.0 / 256.0);
}

#[test]
fn the_offered_mission_selects_its_own_difficulty_and_sources_advance_two_steps() {
    let mut g = Game::new_full(2, 24, 16, 774_260, 250, 0, false);
    for owner in 0..2 {
        let settler = g
            .player_unit_ids(owner)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        g.found_city_for(owner, g.units[&settler].pos, None);
    }
    let home = g.player_city_ids(0)[0];
    let city = g.player_city_ids(1)[0];
    g.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    assert!(g.complete_item(
        0,
        home,
        &Item::Unit {
            unit: crate::name!("spy")
        }
    ));
    let spy = *g.spies.keys().next().unwrap();
    g.spies.get_mut(&spy).unwrap().city = Some(city);
    let mission = SpyMission {
        kind: "gain_sources".to_string(),
        city,
        target: g.cities[&city].pos,
        started: g.turn,
        ends: g.turn,
    };
    let chance = |game: &Game, kind: &str| {
        game.spy_success_chance(
            spy,
            &SpyMission {
                kind: kind.to_string(),
                ..mission.clone()
            },
        )
    };
    for (kind, ticks) in [
        ("counterspy", 256),
        ("listening_post", 256),
        ("gain_sources", 256),
        ("fabricate_scandal", 127),
        ("siphon_funds", 127),
        ("foment_unrest", 127),
        ("neutralize_governor", 95),
        ("sabotage_production", 95),
        ("steal_tech_boost", 95),
        ("great_work_heist", 65),
        ("disrupt_rocketry", 65),
        ("breach_dam", 65),
        ("recruit_partisans", 40),
        ("unknown", 0),
    ] {
        assert_eq!(chance(&g, kind), f64::from(ticks) / 256.0, "{kind}");
    }
    g.apply_spy_mission_effect(spy, &mission, true);
    assert_eq!(chance(&g, "disrupt_rocketry"), 127.0 / 256.0);
    assert_eq!(chance(&g, "steal_tech_boost"), 160.0 / 256.0);
    g.turn = g.spies[&spy].sources_until;
    assert_eq!(chance(&g, "disrupt_rocketry"), 65.0 / 256.0);
}
