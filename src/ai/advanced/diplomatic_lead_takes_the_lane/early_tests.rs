use super::*;

fn early_lead(players: usize) -> Game {
    let mut g = Game::new_full(players, 48, 32, 51_204, 250, 0, false);
    for pid in 0..players {
        g.current = pid;
        let unit = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(pid, &crate::game::Action::FoundCity { unit })
            .unwrap();
        if pid != 0 {
            g.record_contact(0, pid);
        }
    }
    g.current = 0;
    g.turn = 92;
    g.players[0].dvp = 6;
    g.players[1].dvp = 4;
    g
}

#[test]
fn a_trailing_culture_plan_needs_the_lead_on_two_turns() {
    let mut g = early_lead(4);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_diplomatic_lead_takes_the_lane();
    ai.take_the_diplomatic_lead(&g, 0);
    ai.take_the_diplomatic_lead(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
    g.turn += 1;
    g.players[1].dvp = 5;
    ai.take_the_diplomatic_lead(&g, 0);
    g.players[0].dvp = 7;
    g.turn += 1;
    ai.take_the_diplomatic_lead(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
    g.turn += 1;
    ai.take_the_diplomatic_lead(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Diplomacy));
}

#[test]
fn early_lead_is_only_for_a_larger_field_and_cannot_override_the_lobby() {
    let target = VictoryTarget::Science;
    let lead = |g: &Game| AdvancedAi::congress_lead_for_switch(g, 0, target);
    let mut g = early_lead(4);
    assert_eq!(lead(&g), Some((6, 4)));
    assert_eq!(AdvancedAi::diplomatic_points_lead(&g, 0), None);
    assert_eq!(
        AdvancedAi::congress_lead_for_switch(&g, 0, VictoryTarget::Religion),
        None
    );
    g.players[0].dvp = 5;
    g.players[1].dvp = 1;
    assert_eq!(lead(&g), None);
    g.players[0].dvp = 6;
    g.victory_conditions.diplomatic = false;
    assert_eq!(lead(&g), None);
    let mut small = early_lead(3);
    assert_eq!(lead(&small), None);
    small.players[0].dvp = 10;
    small.players[1].dvp = 9;
    assert_eq!(lead(&small), Some((10, 9)));
}

#[test]
fn a_competitive_science_seat_does_not_switch() {
    let mut g = early_lead(4);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_diplomatic_lead_takes_the_lane();
    std::sync::Arc::make_mut(&mut g.observed_yield_adjustments)
        .entry(0)
        .or_default()
        .science = 200.0;
    for _ in 0..3 {
        ai.take_the_diplomatic_lead(&g, 0);
        g.turn += 1;
    }
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
}
