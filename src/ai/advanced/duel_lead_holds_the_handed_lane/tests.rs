use super::*;
use crate::name;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// Two majors at peace on open grassland: our four cities (the opening band)
/// in the west with `ours` warriors, the rival's capital in the east with
/// `theirs`. The same board `duel-lead-hands-over-the-lane`'s tests use.
fn board(ours: usize, theirs: usize) -> Game {
    let mut g = Game::new_full(2, 48, 28, 109_120_501, 300, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    for (col, row) in [(4, 6), (4, 13), (4, 20), (10, 10)] {
        g.found_city_for(0, at(col, row), None);
    }
    g.found_city_for(1, at(26, 12), None);
    g.record_contact(0, 1);
    g.current = 0;
    g.turn = 80;
    for i in 0..theirs {
        g.spawn_test_unit("warrior", 1, at(25 + (i % 3) as i32, 10 + (i / 3) as i32));
    }
    for i in 0..ours {
        g.spawn_test_unit("warrior", 0, at(6 + (i % 3) as i32, 8 + (i / 3) as i32));
    }
    g
}

fn ratio(g: &Game) -> f64 {
    g.military_power(0) / g.military_power(1)
}

/// A board whose lead sits in the band: at least the release bar, short of
/// the quarter's lead (045702Z's 1.18x and 1.17x readings).
fn band_board() -> Game {
    for theirs in 4..12 {
        for ours in theirs..2 * theirs {
            let g = board(ours, theirs);
            let r = ratio(&g);
            if (DUEL_HANDED_LANE_RELEASE_RATIO..DUEL_LEAD_POWER_RATIO).contains(&r) {
                return g;
            }
        }
    }
    panic!("no warrior count puts the lead between the release bar and the quarter's lead");
}

/// The live seat's forced set: the city target grows past four, the
/// six-player hand-over and the duel hand-over are armed.
fn lane() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_rapid_city_expansion_2();
    ai.enable_expansion_scales_with_difficulty();
    ai.enable_domination_lane_hands_over();
    ai.enable_duel_lead_hands_over_the_lane();
    ai
}

#[cfg(any())]
fn duel_lead_holds_the_handed_lane_is_a_native_opt_in_off_in_both_controllers() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "duel-lead-holds-the-handed-lane",
        |ai| ai.duel_lead_holds_the_handed_lane,
    );
}

/// T11 045702Z: Conquest at t88 on 1.25x, back to Expansion at t93 on 1.18x
/// with the siege staged. With the gene the handed lane keeps the plan.
#[cfg(any())]
fn a_handed_lane_holds_through_a_smaller_lead_only_with_the_gene() {
    let lead = board(6, 4);
    assert!(ratio(&lead) >= DUEL_LEAD_POWER_RATIO, "{}", ratio(&lead));
    let band = band_board();

    let stock = lane();
    assert_eq!(stock.assess(&lead, 0).strategy, GrandStrategy::Conquest);
    let plan = stock.assess(&band, 0);
    assert!(
        plan.desired_cities > super::super::DOMINATION_HANDOVER_CITIES,
        "{plan:?}"
    );
    assert_eq!(
        plan.strategy,
        GrandStrategy::Expansion,
        "off: the hand-over lets go at {:.2}x",
        ratio(&band)
    );

    let mut held = lane();
    held.enable_duel_lead_holds_the_handed_lane();
    assert_eq!(held.assess(&lead, 0).strategy, GrandStrategy::Conquest);
    assert_eq!(
        held.assess(&band, 0).strategy,
        GrandStrategy::Conquest,
        "on: the handed lane holds at {:.2}x",
        ratio(&band)
    );
}

/// The band alone never hands over: the latch is set only by the full lead.
#[cfg(any())]
fn a_band_lead_without_a_hand_over_keeps_expanding() {
    let band = band_board();
    let mut ai = lane();
    ai.enable_duel_lead_holds_the_handed_lane();
    assert_eq!(ai.assess(&band, 0).strategy, GrandStrategy::Expansion);
    assert!(!ai.duel_lane_handed.get());
}

/// A lead gone below the release bar clears the latch; the band then needs
/// the quarter's lead again.
#[cfg(any())]
fn a_lost_lead_releases_the_latch() {
    let g = board(6, 4);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_duel_lead_holds_the_handed_lane();
    assert!(
        ai.duel_lead_hands_over_logged(&g, 0, 125.0, 100.0),
        "carries the hand-over alone"
    );
    assert!(ai.duel_lane_handed.get());
    assert!(
        ai.duel_lead_hands_over_logged(&g, 0, 117.0, 100.0),
        "held at 1.17x"
    );
    assert!(
        !ai.duel_lead_hands_over_logged(&g, 0, 105.0, 100.0),
        "released at 1.05x"
    );
    assert!(!ai.duel_lane_handed.get());
    assert!(
        !ai.duel_lead_hands_over_logged(&g, 0, 117.0, 100.0),
        "1.17x alone does not re-hand"
    );
}

#[cfg(any())]
fn off_keeps_no_latch_and_the_quarter_bar() {
    let g = board(6, 4);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_duel_lead_hands_over_the_lane();
    assert!(ai.duel_lead_hands_over_logged(&g, 0, 125.0, 100.0));
    assert!(!ai.duel_lane_handed.get(), "off: no state is kept");
    assert!(!ai.duel_lead_hands_over_logged(&g, 0, 117.0, 100.0));
    let none = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(
        !none.duel_lead_hands_over_logged(&g, 0, 200.0, 100.0),
        "both off: nothing"
    );
}
