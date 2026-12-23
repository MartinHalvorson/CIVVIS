use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;

/// Six majors, our capital founded where our settler stands, every rival met
/// and none founded, turn 30, our seat on the Culture target.
fn opening() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(6, 60, 40, 936_811, 650, 0, false);
    let home = g
        .player_unit_ids(0)
        .into_iter()
        .map(|unit| &g.units[&unit])
        .find(|unit| unit.kind == "settler")
        .expect("fixture: our settler")
        .pos;
    g.found_city_for(0, home, None);
    for rival in 1..g.players.len() {
        g.players[0].met.insert(rival);
        g.players[rival].met.insert(0);
    }
    g.turn = 30;
    (g, AdvancedAi::targeting(VictoryTarget::Culture))
}

/// Our capital's tile.
fn capital(g: &Game) -> Pos {
    g.cities
        .values()
        .find(|city| city.owner == 0 && city.is_capital)
        .expect("fixture: our capital")
        .pos
}

/// Found a city for `rival` exactly `tiles` from our capital.
fn rival_city_at(g: &mut Game, rival: usize, tiles: i32) {
    let home = capital(g);
    let pos = g
        .map
        .tiles
        .iter()
        .map(|(pos, _)| *pos)
        .filter(|pos| g.wdist(home, *pos) == tiles)
        .find(|pos| g.cities.values().all(|city| city.pos != *pos))
        .expect("fixture: a free tile at that distance");
    g.found_city_for(rival, pos, None);
}

#[cfg(any())]
fn culture_lane_hands_over_to_a_near_rival_is_opt_in() {
    opt_in_off_in_both_controllers("culture-lane-hands-over-to-a-near-rival", |ai| {
        ai.culture_lane_hands_over_to_a_near_rival
    });
}

/// A met rival's city ten tiles from our capital: under the gene the Culture
/// seat takes Science; off, it keeps Culture.
#[cfg(any())]
fn a_culture_seat_with_a_near_rival_plays_science() {
    let (mut g, mut ai) = opening();
    rival_city_at(&mut g, 1, CULTURE_NEAR_RIVAL_TILES);
    assert_eq!(
        AdvancedAi::culture_near_rival(&g, 0),
        Some((1, CULTURE_NEAR_RIVAL_TILES))
    );
    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture), "off");
    ai.enable_culture_lane_hands_over_to_a_near_rival();
    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}

/// Eleven tiles away, or a neighbour we have not met, is no neighbour.
#[cfg(any())]
fn a_far_or_unmet_rival_leaves_the_lane() {
    let (mut g, mut ai) = opening();
    ai.enable_culture_lane_hands_over_to_a_near_rival();
    rival_city_at(&mut g, 1, CULTURE_NEAR_RIVAL_TILES + 1);
    assert_eq!(AdvancedAi::culture_near_rival(&g, 0), None);
    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture), "far");

    rival_city_at(&mut g, 2, 4);
    g.players[0].met.remove(&2);
    assert_eq!(AdvancedAi::culture_near_rival(&g, 0), None);
    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Culture), "unmet");
}

/// Past the window, without Science, or on another target, nothing changes.
#[cfg(any())]
fn the_window_the_science_lane_and_the_target_bound_it() {
    let (mut g, mut ai) = opening();
    ai.enable_culture_lane_hands_over_to_a_near_rival();
    rival_city_at(&mut g, 1, 3);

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

#[cfg(any())]
fn deity_culture_lane_takes_science_is_opt_in() {
    opt_in_off_in_both_controllers("deity-culture-lane-takes-science", |ai| {
        ai.deity_culture_lane_takes_science
    });
}

/// At Deity the wider rule hands the lane over with no neighbour in sight and
/// past the near-rival window; below Deity, or without Science, it does not.
#[cfg(any())]
fn a_deity_culture_seat_plays_science_wherever_it_stands() {
    let (mut g, mut ai) = opening();
    ai.enable_deity_culture_lane_takes_science();
    g.turn = g.standard_duration(CULTURE_HANDOVER_LAST_STANDARD) + 10;
    assert_eq!(AdvancedAi::culture_near_rival(&g, 0), None);

    g.difficulty = "immortal".into();
    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Culture),
        "below Deity"
    );

    g.difficulty = "deity".into();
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
    ai.hand_over_a_threatened_culture_lane(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}
