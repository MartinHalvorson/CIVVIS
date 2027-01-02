use super::*;
use std::sync::Arc;

const THEIRS: &str = "Orthodoxy";

/// A board of `majors` civilizations where the second has founded a religion.
fn board(majors: usize) -> Game {
    let width = 48.max(8 * majors as i32 + 8);
    let mut g = Game::new_full(majors, width, 24, 581144, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    for pid in 0..majors {
        g.found_city_for(pid, (4 + pid as i32 * 8, 8), None);
        if pid > 0 {
            g.record_contact(0, pid);
        }
    }
    g.players[1].religion = Some(THEIRS.into());
    g.turn = 60;
    g
}

fn seat(g: &Game, on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if on {
        ai.enable_adaptive_early_victory();
    } else {
        ai.disable_adaptive_early_victory();
    }
    ai.disable_faith_war_at_match_point_2();
    ai.reads_the_table(g, 0);
    ai
}

#[test]
fn a_table_of_any_size_with_religion_open_is_the_only_game_it_reads() {
    for majors in 2..=6 {
        let mut g = board(majors);
        assert!(
            seat(&g, true).fights_the_converter(),
            "{majors} civilizations"
        );
        assert!(!seat(&g, false).fights_the_converter(), "the gene is off");
        g.victory_conditions.religious = false;
        assert!(!seat(&g, true).fights_the_converter());
    }
}

#[test]
fn a_team_answers_a_faith_together() {
    let mut g = board(4);
    for (pid, player) in g.players.iter_mut().take(4).enumerate() {
        player.team = Some(pid % 2);
    }
    assert!(!seat(&g, true).fights_the_converter());
}

#[test]
fn a_live_seat_keeps_the_genes_it_was_given() {
    let mut g = board(2);
    Arc::make_mut(&mut g.host_observed).insert((4, 8));
    let mut ai = seat(&g, true);
    assert!(!ai.fights_the_converter());
    ai.enable_faith_war_at_match_point_2();
    assert!(ai.fights_the_converter());
}

/// `board`, with the founder playing Deity's bonuses and nobody else's.
fn board_with_a_stronger_founder(majors: usize) -> Game {
    let mut g = board(majors);
    g.difficulty = "deity".into();
    g.handicap_exempt = (0..majors).filter(|&pid| pid != 1).collect();
    g
}

#[test]
fn a_founder_with_more_bonuses_is_met_early_at_three_and_more() {
    for majors in 2..=5 {
        let g = board_with_a_stronger_founder(majors);
        assert_eq!(
            seat(&g, true).meets_the_converter_early(&g, 0, 1),
            majors >= 3,
            "{majors} civilizations"
        );
        assert!(!seat(&g, false).meets_the_converter_early(&g, 0, 1));
        let level = level_board(majors);
        assert!(!seat(&level, true).meets_the_converter_early(&level, 0, 1));
    }
}

#[test]
fn a_bench_seat_that_plays_as_a_live_one_does_not_meet_it_early() {
    let g = board_with_a_stronger_founder(5);
    let mut ai = seat(&g, true);
    assert!(ai.fights_the_converter() && ai.meets_the_converter_early(&g, 0, 1));
    ai.set_keeps_its_assignment();
    ai.reads_the_table(&g, 0);
    assert!(!ai.fights_the_converter());
    assert!(!ai.meets_the_converter_early(&g, 0, 1));
}

#[test]
fn a_discount_on_our_own_yields_makes_nobody_else_stronger() {
    use crate::game::RivalYieldCurve;
    let mut g = board(5);
    g.difficulty = "prince".into();
    // Seats 0 and 4 stand for simulated rivals here; the founder has no bonus.
    g.handicap_exempt = (1..4).collect();
    let mut curve = RivalYieldCurve::of_rhai();
    curve.production = 0.5;
    g.ai_yield_curve = Some(curve);
    assert!(g.handicap_yield_pct(0).production < 0.0);
    assert_eq!(g.handicap_yield_pct(1).production, 0.0);
    let ai = seat(&g, true);
    assert!(!ai.meets_the_converter_early(&g, 0, 1));
    assert!(!ai.culture_leader_bars_pact(&g, 0, 1));
}

/// Everybody on the same bonuses, at a high level.
fn level_board(majors: usize) -> Game {
    let mut g = board(majors);
    g.difficulty = "deity".into();
    g
}

#[test]
fn it_gets_no_friendship_before_it_has_turned_anybody() {
    let strong = board_with_a_stronger_founder(4);
    assert!(seat(&strong, true).faith_war_v2_bars_pact(&strong, 0, 1));
    let level = level_board(4);
    assert!(!seat(&level, true).faith_war_v2_bars_pact(&level, 0, 1));
}

#[test]
fn the_war_opens_at_the_first_city_that_turns() {
    for (mut g, early) in [
        (board_with_a_stronger_founder(4), true),
        (level_board(4), false),
    ] {
        assert!(seat(&g, true).faith_war_v2_reading(&g, 0, 1).is_none());
        g.found_city_for(0, (4, 14), None);
        g.found_city_for(0, (4, 2), None);
        let first = g.player_city_ids(0)[0];
        let city = g.cities.get_mut(&first).unwrap();
        city.atheist_pressure = 0.0;
        city.pressure.insert(THEIRS.into(), 100.0);
        let missionary = g.spawn_test_unit("missionary", 1, (6, 8));
        g.units.get_mut(&missionary).unwrap().religion = Some(THEIRS.into());
        g.current = 0;
        let mut ai = seat(&g, true);
        assert_eq!(ai.faith_war_v2_reading(&g, 0, 1).is_some(), early);
        assert_eq!(ai.faith_war_at_match_point_2_opening(&mut g, 0), early);
        assert_eq!(g.is_at_war(0, 1), early);
    }
}

#[test]
fn a_larger_table_answers_every_founder_and_meets_only_the_stronger_early() {
    let mut g = board_with_a_stronger_founder(5);
    g.players[2].religion = Some("Islam".into());
    let ai = seat(&g, true);
    for founder in [1, 2] {
        assert!(ai.answers_the_faith_of(&g, 0, founder));
        assert_eq!(ai.meets_the_converter_early(&g, 0, founder), founder == 1);
        assert!(!seat(&g, false).answers_the_faith_of(&g, 0, founder));
    }
}

#[test]
fn a_seat_with_only_stronger_rivals_keeps_the_later_answer() {
    for majors in 3..=5 {
        let mut g = board_with_a_stronger_founder(majors);
        g.handicap_exempt = [0].into();
        let ai = seat(&g, true);
        assert!(
            !ai.meets_the_converter_early(&g, 0, 1),
            "{majors} civilizations"
        );
        assert!(ai.answers_the_faith_of(&g, 0, 1));
    }
}

#[test]
fn beside_a_person_a_larger_table_leaves_its_own_religion_seat_alone() {
    for majors in 4..=6 {
        let mut g = level_board(majors);
        let mut ai = seat(&g, true);
        assert!(ai.answers_the_faith_of(&g, 0, 1), "{majors} computers");
        ai.table_has_one_faith = true;
        ai.reads_the_table(&g, 0);
        assert_eq!(ai.answers_the_faith_of(&g, 0, 1), majors <= SMALL_TABLE);
        g.human_seats = [1].into();
        ai.reads_the_table(&g, 0);
        assert!(ai.answers_the_faith_of(&g, 0, 1), "the person's");
    }
}

/// Every city of the first `convert` rivals of the founder, seat 1, turned to it.
fn turn_others(g: &mut Game, convert: usize) {
    for pid in (2..).take(convert) {
        for cid in g.player_city_ids(pid) {
            let city = g.cities.get_mut(&cid).unwrap();
            city.pressure.clear();
            city.pressure.insert(THEIRS.into(), 1000.0);
        }
        assert!(g.civ_follows_religion(pid, THEIRS));
    }
}

#[test]
fn a_faith_that_holds_a_third_of_the_others_gets_no_pact() {
    // Majors, and the converts among the founder's rivals that make a third.
    for (majors, third) in [(4, 1), (6, 2), (7, 2)] {
        for converts in 0..=third {
            let mut g = level_board(majors);
            turn_others(&mut g, converts);
            let barred = converts == third;
            let ai = seat(&g, true);
            assert_eq!(
                ai.faith_war_v2_bars_pact(&g, 0, 1),
                barred,
                "{converts} of {majors}"
            );
            assert_eq!(ai.converter_bars_pact(&g, 0, 1), barred);
            assert!(!ai.converter_bars_pact(&g, 0, 2), "a rival with no faith");
            assert!(!seat(&g, false).converter_bars_pact(&g, 0, 1));
        }
    }
}

/// World Rankings counts a convert we have never met without naming it, so the
/// founder met today is no friend for it.
#[test]
fn a_convert_we_have_never_met_counts_toward_the_third() {
    let mut g = level_board(4);
    turn_others(&mut g, 1);
    let stranger = 2;
    g.players[0].met.remove(&stranger);
    g.players[stranger].met.remove(&0);
    let view = g.player_decision_view(0);
    assert_eq!(view.religious_conversion_from_host(1), Some((1, 4)));
    assert_eq!(view.majority_religion_of(stranger), None, "not whose it is");
    assert_eq!(view.religious_conversion_from_host(3), None, "no founder");
    assert!(seat(&view, true).faith_war_v2_bars_pact(&view, 0, 1));

    // A founder we have not met shows nothing at all.
    g.players[0].met.remove(&1);
    g.players[1].met.remove(&0);
    let view = g.player_decision_view(0);
    assert_eq!(view.religious_conversion_from_host(1), None);
}

#[test]
fn a_live_seat_asks_the_third_only_with_the_gene() {
    let mut g = level_board(6);
    turn_others(&mut g, 2);
    Arc::make_mut(&mut g.host_observed).insert((4, 8));
    let mut ai = seat(&g, true);
    ai.enable_faith_war_at_match_point_2();
    assert!(!ai.faith_war_v2_bars_pact(&g, 0, 1));
    assert!(!ai.converter_bars_pact(&g, 0, 1));
    ai.enable_converter_gets_no_pact();
    assert!(ai.faith_war_v2_bars_pact(&g, 0, 1));
    assert!(ai.converter_bars_pact(&g, 0, 1));
}

/// Seat 0 of a live board with `faith-war-at-match-point-2`, told `table`, once
/// it has opened. Seat 1 founded the religion; seat `person` is the person's.
fn told_raw(g: &mut Game, table: &str, person: Option<usize>) -> AdvancedAi {
    Arc::make_mut(&mut g.host_observed).insert((4, 8));
    g.human_seats = person.into_iter().collect();
    g.turn = 1;
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    ai.enable_faith_war_at_match_point_2();
    crate::strategies::sit_at(&mut ai, table).unwrap();
    ai.choose_early_victory(g, 0);
    ai.reads_the_table(g, 0);
    ai
}

fn told(g: &mut Game, table: &str, person: Option<usize>) -> AdvancedAi {
    let mut ai = told_raw(g, table, person);
    let dealt = ai.races_dealt(g);
    if dealt.len() > 1 && dealt.contains(&Some(VictoryTarget::Religion)) {
        ai.table_has_one_faith = true;
    }
    ai.reads_the_table(g, 0);
    ai
}

#[test]
fn by_default_a_dealt_table_treats_human_and_computer_founders_symmetrically() {
    let mut g = level_board(5);
    for person in [Some(4), Some(1), None] {
        let ai = told_raw(&mut g, "jack:me,holy,tourist,swing", person);
        assert!(!ai.table_has_one_faith);
        assert!(!ai.is_our_tables_faith(&g, 1));
        assert!(ai.answers_the_faith_of(&g, 0, 1));
    }
}

#[test]
fn with_the_gene_a_table_leaves_its_own_crusade_alone() {
    let ours = "jack:me,holy,tourist,swing";
    let mut g = level_board(5);
    // The founder is LeapOfFaith's; the person sits elsewhere and may be unmet.
    for person in [Some(4), None] {
        let ai = told(&mut g, ours, person);
        assert!(ai.is_our_tables_faith(&g, 1));
        assert!(!ai.answers_the_faith_of(&g, 0, 1));
        assert!(!ai.faith_war_v2_bars_pact(&g, 0, 1));
    }
    // The person's own religion is answered, by a met founder at once.
    let ai = told(&mut g, ours, Some(1));
    assert!(ai.answers_the_faith_of(&g, 0, 1));
    assert!(ai.faith_war_v2_bars_pact(&g, 0, 1));
}

#[test]
fn with_the_gene_a_strangers_faith_is_still_answered() {
    let mut g = level_board(5);
    for (table, why) in [
        ("jack:me,holy", "Civilization VI plays the other rivals"),
        ("jack:me", "alone at the table"),
        (
            "tourist:me,swing,siege,moonshot",
            "nobody plays for Religion",
        ),
    ] {
        let ai = told(&mut g, table, Some(4));
        assert!(!ai.is_our_tables_faith(&g, 1), "{why}");
        assert!(ai.answers_the_faith_of(&g, 0, 1), "{why}");
    }
}

#[test]
fn a_small_table_that_met_the_persons_faith_still_spares_its_own_crusade() {
    // Seat 1 plays for Religion beside us; the person in seat 3 founded one too,
    // which is what makes a live seat answer a faith without the gene.
    let mut g = level_board(4);
    g.players[3].religion = Some("Islam".into());
    let mut ai = told(&mut g, "jack:me,holy,tourist", Some(3));
    ai.disable_faith_war_at_match_point_2();
    assert!(ai.fights_the_converter());
    assert!(ai.answers_the_faith_of(&g, 0, 3), "the person's");
    assert!(!ai.answers_the_faith_of(&g, 0, 1), "our own table's");
}

#[test]
fn a_table_reads_no_threat_in_its_own_crusade() {
    let mut g = level_board(5);
    // The founder and two others follow the religion: 60% of the civilizations.
    for pid in 1..4 {
        let city = g.player_city_ids(pid)[0];
        let city = g.cities.get_mut(&city).unwrap();
        city.atheist_pressure = 0.0;
        city.pressure.insert(THEIRS.into(), 600.0);
    }
    let table = "jack:me,holy,tourist,swing";
    let religion = (GrandStrategy::Religion, 60);
    let ai = told(&mut g, table, Some(4));
    assert_ne!(ai.rival_pressure(&g, 1).0, GrandStrategy::Religion);
    // The person's religion counts, and so does a stranger's.
    let ai = told(&mut g, table, Some(1));
    assert_eq!(ai.rival_pressure(&g, 1), religion);
    let ai = told(&mut g, "jack:me", Some(4));
    assert_eq!(ai.rival_pressure(&g, 1), religion);
    // The rival that plays for it goes on reading the race.
    let mut ai = told(&mut g, "holy:me,jack,tourist,swing", Some(4));
    ai.victory_target = Some(VictoryTarget::Religion);
    assert_eq!(ai.rival_pressure(&g, 1), religion);
}

#[test]
fn large_no_barbarians_board_skips_handicap_only_early_converter_pact_bar() {
    let mut g = Game::new_full(6, 74, 46, 731_002, 250, 0, false);
    assert!(g.barb_pid.is_none());
    for pid in 0..6 {
        if g.player_city_ids(pid).is_empty() {
            let x = 6 + (pid as i32) * 10;
            g.found_city_for(pid, (x, 12), None);
        }
    }
    for other in 1..6 {
        g.record_contact(0, other);
    }
    g.difficulty = "immortal".into();
    g.handicap_exempt = (0..6).filter(|&pid| pid != 1).collect();

    let mut ai = AdvancedAi::new();
    ai.guards_its_faith = true;
    assert!(
        !ai.meets_the_converter_early(&g, 0, 1),
        "large No-Barbarians planning seat skips handicap-only early converter bar"
    );

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(
        frozen.meets_the_converter_early(&g, 0, 1),
        "frozen rival preserves legacy handicap early-converter bar"
    );

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    assert!(
        ai.meets_the_converter_early(&with_barbs, 0, 1),
        "Barbarian-active board preserves legacy handicap early-converter bar"
    );
}

/// The simulator's chairs for Firaxis's AI and RHAI answer no founder, as the
/// real ones do not.
#[test]
fn a_chair_that_stands_for_the_games_own_player_guards_no_faith() {
    for majors in [4, 6, 10] {
        let mut g = level_board(majors);
        turn_others(&mut g, majors / 2);
        let ours = seat(&g, true);
        assert!(ours.answers_the_faith_of(&g, 0, 1), "{majors} players");
        assert!(ours.faith_war_v2_bars_pact(&g, 0, 1), "{majors} players");
        let mut chair = seat(&g, true);
        chair.set_rival_guards_no_faith();
        chair.reads_the_table(&g, 0);
        assert!(!chair.guards_its_faith, "{majors} players");
        assert!(!chair.answers_the_faith_of(&g, 0, 1), "{majors} players");
        assert!(!chair.faith_war_v2_bars_pact(&g, 0, 1), "{majors} players");
    }
}
