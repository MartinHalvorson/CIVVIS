use super::*;
use crate::name;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

fn plan(turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: turn,
        rush: false,
    }
}

/// `majors` majors at peace on open grassland, past the opening: our three
/// cities in the west working on Monuments, the rival's three cities in the
/// east, of which we have explored only the first (142109Z: 1 of Cree's
/// 6-7 cities known). No unit stands anywhere.
fn board(majors: usize) -> (Game, Vec<u32>, Vec<u32>) {
    let mut g = Game::new_full(majors, 48, 28, 109_120_801, 300, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let ours: Vec<u32> = [(4, 6), (4, 13), (8, 10)]
        .into_iter()
        .map(|(col, row)| g.found_city_for(0, at(col, row), None))
        .collect();
    let theirs: Vec<u32> = [(30, 12), (40, 6), (40, 20)]
        .into_iter()
        .map(|(col, row)| g.found_city_for(1, at(col, row), None))
        .collect();
    for other in 1..majors {
        g.record_contact(0, other);
    }
    g.current = 0;
    g.turn = 80;
    let first = g.cities[&theirs[0]].pos;
    for cid in &theirs[1..] {
        let pos = g.cities[cid].pos;
        for tile in g.wdisk(pos, 3) {
            g.players[0].explored.remove(&tile);
        }
    }
    g.players[0].explored.insert(first);
    for cid in &ours {
        g.cities.get_mut(cid).unwrap().queue = vec![Item::Building {
            building: name!("monument"),
        }];
    }
    (g, ours, theirs)
}

fn charting() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_duel_scout_charts_the_rival();
    ai
}

fn scout_heads(g: &Game, cities: &[u32]) -> usize {
    cities
        .iter()
        .filter(|cid| {
            matches!(g.cities[cid].queue.first(), Some(Item::Unit { unit })
                if g.rules.units[unit.as_str()].promotion_class == "recon")
        })
        .count()
}

#[cfg(any())]
fn duel_scout_charts_the_rival_is_a_native_opt_in_off_in_both_controllers() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "duel-scout-charts-the-rival",
        |ai| ai.duel_scout_charts_the_rival,
    );
}

/// 142109Z t17-t75: no land scout, every queue working, 1 of the rival's
/// cities known. Off: nothing. On: one city puts a Scout at its head.
#[cfg(any())]
fn a_blind_duel_seat_lays_down_one_scout_only_with_the_gene() {
    let (mut g, ours, _) = board(2);
    assert_eq!(BasicAi::rival_cities_known(&g, 0, 1), 1);
    let mut off = AdvancedAi::targeting(VictoryTarget::Domination);
    off.claim_queue_for_the_duel_scout(&mut g, 0, &plan(80));
    assert_eq!(scout_heads(&g, &ours), 0, "off: every queue is untouched");
    assert_eq!(off.duel_rival_to_chart(&g, 0), None);

    let mut ai = charting();
    assert_eq!(ai.duel_rival_to_chart(&g, 0), Some(1));
    ai.claim_queue_for_the_duel_scout(&mut g, 0, &plan(80));
    assert_eq!(scout_heads(&g, &ours), 1, "on: one city takes the Scout");
    assert_eq!(g.players[0].counters["duel_scout_claims"], 1);

    // A Scout already queued is the eye: no second claim.
    ai.duel_scout_claimed_turn = None;
    ai.claim_queue_for_the_duel_scout(&mut g, 0, &plan(80));
    assert_eq!(scout_heads(&g, &ours), 1);
    assert_eq!(g.players[0].counters["duel_scout_claims"], 1);
}

#[cfg(any())]
fn a_standing_scout_or_a_charted_rival_needs_no_claim() {
    let (mut g, ours, theirs) = board(2);
    g.spawn_test_unit("scout", 0, at(10, 10));
    charting().claim_queue_for_the_duel_scout(&mut g, 0, &plan(80));
    assert_eq!(scout_heads(&g, &ours), 0, "a Scout stands");

    let (mut g, ours, theirs2) = board(2);
    assert_eq!(theirs, theirs2);
    for cid in &theirs2 {
        let pos = g.cities[cid].pos;
        g.players[0].explored.insert(pos);
    }
    let mut ai = charting();
    assert_eq!(ai.duel_rival_to_chart(&g, 0), None, "every city is known");
    ai.claim_queue_for_the_duel_scout(&mut g, 0, &plan(80));
    assert_eq!(scout_heads(&g, &ours), 0);
}

#[cfg(any())]
fn the_claim_waits_out_the_opening_and_its_own_gap() {
    let (mut g, ours, _) = board(2);
    let opening = g.standard_duration(DUEL_SCOUT_FROM_STANDARD);
    g.turn = opening - 1;
    let mut ai = charting();
    ai.claim_queue_for_the_duel_scout(&mut g, 0, &plan(opening - 1));
    assert_eq!(scout_heads(&g, &ours), 0, "inside the opening");

    let (mut g, ours, _) = board(2);
    let mut ai = charting();
    ai.duel_scout_claimed_turn = Some(g.turn - 1);
    ai.claim_queue_for_the_duel_scout(&mut g, 0, &plan(80));
    assert_eq!(scout_heads(&g, &ours), 0, "a claim one turn ago");
    let gap = g.standard_duration(DUEL_SCOUT_CLAIM_GAP_STANDARD);
    ai.duel_scout_claimed_turn = Some(g.turn - gap);
    ai.claim_queue_for_the_duel_scout(&mut g, 0, &plan(80));
    assert_eq!(scout_heads(&g, &ours), 1, "the gap has run");
}

#[cfg(any())]
fn a_soldier_at_the_head_keeps_its_queue() {
    let (mut g, ours, _) = board(2);
    for cid in &ours {
        g.cities.get_mut(cid).unwrap().queue = vec![Item::Unit {
            unit: name!("warrior"),
        }];
    }
    charting().claim_queue_for_the_duel_scout(&mut g, 0, &plan(80));
    assert_eq!(scout_heads(&g, &ours), 0);
}

#[cfg(any())]
fn a_three_major_world_is_no_duel() {
    let (mut g, ours, _) = board(3);
    let mut ai = charting();
    assert_eq!(ai.duel_rival_to_chart(&g, 0), None);
    ai.claim_queue_for_the_duel_scout(&mut g, 0, &plan(80));
    assert_eq!(scout_heads(&g, &ours), 0);
}

/// The hunt and the passage price read the duel rival's unseen cities.
#[cfg(any())]
fn the_hunt_takes_the_duel_rival_only_with_the_gene() {
    let (g, _, _) = board(2);
    let off = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(!off.hunted_rivals(&g, 0).contains(&1));
    assert!(charting().hunted_rivals(&g, 0).contains(&1));
    assert_eq!(
        charting().find_the_capital_passage_gold(&g, 0, 1),
        Some(super::super::find_the_capital::FIND_CAPITAL_PASSAGE_GOLD)
    );
}
