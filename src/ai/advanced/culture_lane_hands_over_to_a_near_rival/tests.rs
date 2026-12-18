use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;

/// Six majors with founded capitals, our seat on the Culture target, at
/// turn 30 and every rival met.
fn opening() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(6, 60, 40, 936_811, 650, 0, false);
    for pid in 0..g.players.len() {
        if let Some(settler) = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
        {
            let _ = g.apply(pid, &Action::FoundCity { unit: settler });
        }
    }
    for rival in 1..g.players.len() {
        g.players[0].met.insert(rival);
        g.players[rival].met.insert(0);
    }
    g.turn = 30;
    (g, AdvancedAi::targeting(VictoryTarget::Culture))
}

/// Our capital's tile.
fn capital(g: &Game) -> Pos {
    g.player_city_ids(0)
        .into_iter()
        .map(|cid| &g.cities[&cid])
        .find(|city| city.is_capital)
        .expect("fixture: our capital")
        .pos
}

/// Every rival city moved to stand `tiles` from our capital (the first
/// rival's) or far from it (the rest), so one rival alone is the neighbour.
fn neighbour_at(g: &mut Game, tiles: i32) {
    let home = capital(g);
    let near = g
        .map
        .iter()
        .map(|(pos, _)| *pos)
        .find(|pos| g.wdist(home, *pos) == tiles)
        .expect("fixture: a tile at that distance");
    let far = g
        .map
        .iter()
        .map(|(pos, _)| *pos)
        .max_by_key(|pos| (g.wdist(home, *pos), *pos))
        .expect("fixture: a far tile");
    let rivals: Vec<u32> = g
        .cities
        .values()
        .filter(|city| city.owner != 0)
        .map(|city| city.id)
        .collect();
    for (index, cid) in rivals.into_iter().enumerate() {
        g.cities.get_mut(&cid).unwrap().pos = if index == 0 { near } else { far };
    }
}

#[test]
fn culture_lane_hands_over_to_a_near_rival_is_opt_in() {
    opt_in_off_in_both_controllers("culture-lane-hands-over-to-a-near-rival", |ai| {
        ai.culture_lane_hands_over_to_a_near_rival
    });
}

/// A met rival's city ten tiles from our capital: under the gene the Culture
/// seat takes Science; off, it keeps Culture.
#[test]
fn a_culture_seat_with_a_near_rival_plays_science() {
    let (mut g, mut ai) = opening();
    neighbour_at(&mut g, CULTURE_NEAR_RIVAL_TILES);
    assert!(AdvancedAi::culture_near_rival(&g, 0).is_some());
    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture), "off");
    ai.enable_culture_lane_hands_over_to_a_near_rival();
    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}

/// Eleven tiles away, or a neighbour we have not met, is no neighbour.
#[test]
fn a_far_or_unmet_rival_leaves_the_lane() {
    let (mut g, mut ai) = opening();
    ai.enable_culture_lane_hands_over_to_a_near_rival();
    neighbour_at(&mut g, CULTURE_NEAR_RIVAL_TILES + 1);
    assert_eq!(AdvancedAi::culture_near_rival(&g, 0), None);
    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture), "far");

    neighbour_at(&mut g, 4);
    let near = g
        .cities
        .values()
        .find(|city| city.owner != 0 && g.wdist(capital(&g), city.pos) == 4)
        .map(|city| city.owner)
        .unwrap();
    g.players[0].met.remove(&near);
    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture), "unmet");
}

/// Past the window, without Science, or on another target, nothing changes.
#[test]
fn the_window_the_science_lane_and_the_target_bound_it() {
    let (mut g, mut ai) = opening();
    ai.enable_culture_lane_hands_over_to_a_near_rival();
    neighbour_at(&mut g, 3);

    g.turn = g.standard_duration(CULTURE_HANDOVER_LAST_STANDARD) + 1;
    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture), "late");

    g.turn = 30;
    g.victory_conditions =
        crate::game::VictoryConditions::parse("culture,domination,score").unwrap();
    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Culture),
        "no Science"
    );

    g.victory_conditions =
        crate::game::VictoryConditions::parse("science,culture,domination,score").unwrap();
    let mut religion = AdvancedAi::targeting(VictoryTarget::Religion);
    religion.enable_culture_lane_hands_over_to_a_near_rival();
    religion.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(
        religion.victory_target,
        Some(VictoryTarget::Religion),
        "other target"
    );

    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}
