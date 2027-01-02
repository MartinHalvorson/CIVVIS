use super::*;
use std::sync::Arc;

/// A board of `majors` civilizations that have all met us, where the second
/// plays King's bonuses and nobody else's.
fn board(majors: usize) -> Game {
    let mut g = Game::new_full(majors, 48, 24, 581144, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    for pid in 0..majors {
        g.found_city_for(pid, (4 + pid as i32 * 7, 8), None);
        if pid > 0 {
            g.record_contact(0, pid);
        }
    }
    g.turn = 90;
    g.difficulty = "king".into();
    g.handicap_exempt = (0..majors).filter(|&pid| pid != 1).collect();
    g
}

/// The rival's visitors, and the most any other civilization has at home.
fn tourists(g: &mut Game, visiting: usize, at_home: usize) {
    let seats = g.players.len();
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    for pid in 0..seats {
        let row = stats.entry(pid).or_default();
        row.foreign_tourists = Some(if pid == 1 { visiting } else { 0 });
        row.domestic_tourists = Some(at_home);
    }
    g.board_written();
}

fn seat() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    ai
}

#[test]
fn a_bench_seat_that_plays_as_a_live_one_leaves_the_leader_alone() {
    let mut g = board(4);
    tourists(&mut g, 30, 40);
    let mut ai = seat();
    assert_eq!(ai.culture_leader_race(&g, 0, 1), Some(75));
    ai.set_keeps_its_assignment();
    assert_eq!(ai.culture_leader_race(&g, 0, 1), None);
    assert!(!ai.culture_leader_bars_pact(&g, 0, 1));
}

#[test]
fn a_quarter_of_the_race_is_war_and_the_first_visitor_ends_friendship() {
    let mut g = board(4);
    let ai = seat();
    for (visiting, bars_pact, race) in [
        (0, false, None),
        (2, true, None),
        (9, true, None),
        (10, true, Some(25)),
        (30, true, Some(75)),
    ] {
        tourists(&mut g, visiting, 40);
        assert_eq!(
            ai.culture_leader_bars_pact(&g, 0, 1),
            bars_pact,
            "{visiting}"
        );
        assert_eq!(ai.culture_leader_race(&g, 0, 1), race, "{visiting}");
        assert_eq!(ai.culture_leader_race(&g, 0, 2), None, "no bonuses");
    }
    // A handful of visitors is no race, whatever the percentage.
    tourists(&mut g, 2, 4);
    assert_eq!(ai.culture_leader_race(&g, 0, 1), None);
}

#[test]
fn it_is_fought_only_where_it_can_win_and_we_are_not_alone() {
    let reads = |g: &Game| seat().culture_leader_race(g, 0, 1).is_some();
    for majors in 2..=6 {
        let mut g = board(majors);
        tourists(&mut g, 20, 40);
        assert_eq!(reads(&g), majors > 2, "{majors} civilizations");
    }
    let mut g = board(4);
    tourists(&mut g, 20, 40);
    let mut off = seat();
    off.disable_adaptive_early_victory();
    assert_eq!(off.culture_leader_race(&g, 0, 1), None, "the gene is off");

    let mut closed = g.clone();
    closed.victory_conditions.culture = false;
    assert!(!reads(&closed), "it cannot win by Culture");
    let mut teams = g.clone();
    for (pid, player) in teams.players.iter_mut().take(4).enumerate() {
        player.team = Some(pid % 2);
    }
    assert!(!reads(&teams));
    Arc::make_mut(&mut g.host_observed).insert((4, 8));
    assert!(!reads(&g), "a live seat keeps the genes it was given");
}

/// The second civilization's visitors and the third's, of 40 needed, and what
/// the second knows where everybody else knows 50 technologies and civics.
fn race(g: &mut Game, first: usize, second: usize, knows: usize) {
    tourists(g, first, 40);
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    for (pid, row) in stats.iter_mut() {
        row.techs = Some(if *pid == 1 { knows - 20 } else { 30 });
        row.civics = Some(20);
    }
    if let Some(row) = stats.get_mut(&2) {
        row.foreign_tourists = Some(second);
    }
    g.board_written();
}

#[test]
fn a_rival_that_runs_away_is_answered_without_any_bonuses() {
    let reads = |g: &mut Game, first: usize, second: usize, knows: usize| {
        race(g, first, second, knows);
        let ai = seat();
        (
            ai.culture_leader_bars_pact(g, 0, 1),
            ai.culture_leader_race(g, 0, 1),
        )
    };
    let mut level = board(4);
    level.handicap_exempt.clear();
    let mut alone = board(4);
    alone.handicap_exempt = [0].into();
    for g in [&mut level, &mut alone] {
        assert_eq!(reads(g, 3, 0, 60), (false, None), "it has hardly begun");
        assert_eq!(reads(g, 4, 0, 60), (true, None));
        assert_eq!(reads(g, 10, 10, 60), (true, Some(25)));
        assert_eq!(reads(g, 10, 11, 60), (false, None), "it does not lead");
        assert_eq!(reads(g, 10, 0, 50), (false, None), "it knows no more");
    }
    let mut duel = board(2);
    duel.handicap_exempt.clear();
    tourists(&mut duel, 20, 40);
    assert_eq!(seat().culture_leader_race(&duel, 0, 1), None);

    // More bonuses are answered in any race.
    assert_eq!(reads(&mut board(4), 10, 11, 50), (true, Some(25)));
}

/// A rival of the Workshop's: it plays by a live seat's rules.
fn live_rival() -> AdvancedAi {
    let mut ai = seat();
    ai.victory_planning = true;
    ai.set_keeps_its_assignment();
    ai
}

/// Such a rival beside one that plays for Religion.
fn rival_beside_a_crusader() -> AdvancedAi {
    let mut ai = live_rival();
    let named = |victory| TableSeat {
        victory: Some(victory),
        names_it_late: false,
        no_prophet: false,
    };
    ai.sit_at(
        vec![
            named(VictoryTarget::Science),
            named(VictoryTarget::Religion),
        ],
        0,
    );
    ai
}

#[test]
fn a_person_who_runs_away_is_left_to_the_crusade_while_it_can_win() {
    let mut g = board(4);
    g.handicap_exempt.clear();
    g.human_seats.insert(1);
    race(&mut g, 10, 0, 60);
    let ai = rival_beside_a_crusader();
    let answers = |g: &Game| {
        let bars = ai.culture_leader_bars_pact(g, 0, 1);
        assert_eq!(bars, ai.culture_leader_race(g, 0, 1).is_some());
        bars
    };
    let follow = |g: &mut Game, pids: &[usize]| {
        let seen = Arc::make_mut(&mut g.observed_majority_religion);
        seen.clear();
        seen.extend(pids.iter().map(|&pid| (pid, "Orthodoxy".to_string())));
        g.board_written();
    };

    g.players[2].religion = Some("Orthodoxy".into());
    for converted in [&[][..], &[2], &[2, 3], &[0, 2], &[0, 1, 2, 3]] {
        follow(&mut g, converted);
        assert!(!answers(&g), "it can still win: {converted:?}");
    }
    follow(&mut g, &[0, 2, 3]);
    assert!(answers(&g), "only the person is left");

    // Nobody but the person has a religion.
    follow(&mut g, &[]);
    g.players[2].religion = None;
    g.players[1].religion = Some("Orthodoxy".into());
    assert!(answers(&g), "the crusader founded none");
    g.players[0].met.remove(&3);
    assert!(!answers(&g), "its founder may be the one we have not met");
    g.players[0].met.insert(3);

    g.players[2].religion = Some("Catholicism".into());
    assert!(!answers(&g));
    g.victory_conditions.religious = false;
    assert!(answers(&g), "no crusade");
}

#[test]
fn a_live_rival_answers_a_person_who_runs_away() {
    let reads = |g: &mut Game, first: usize, second: usize, knows: usize| {
        race(g, first, second, knows);
        let ai = live_rival();
        (
            ai.culture_leader_bars_pact(g, 0, 1),
            ai.culture_leader_race(g, 0, 1),
        )
    };
    let mut g = board(4);
    g.handicap_exempt.clear();
    assert_eq!(reads(&mut g, 10, 0, 60), (false, None), "no person");

    g.human_seats.insert(1);
    assert_eq!(reads(&mut g, 0, 0, 60), (true, None), "whatever their race");
    assert_eq!(reads(&mut g, 9, 0, 60), (true, None));
    assert_eq!(reads(&mut g, 10, 0, 60), (true, Some(25)));
    assert_eq!(reads(&mut g, 10, 11, 60), (true, None), "they do not lead");
    assert_eq!(reads(&mut g, 10, 0, 50), (false, None), "they know no more");

    race(&mut g, 10, 0, 60);
    let ai = live_rival();
    assert!(!ai.culture_leader_bars_pact(&g, 0, 2), "another rival");
    let mut frozen = live_rival();
    frozen.victory_planning = false;
    assert!(!frozen.culture_leader_bars_pact(&g, 0, 1));
    g.human_seats.insert(0);
    assert!(
        !ai.culture_leader_bars_pact(&g, 0, 1),
        "a person's own seat"
    );

    // Everybody else knows 30 and the person 39, then 40.
    g.human_seats.remove(&0);
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    for (pid, row) in stats.iter_mut() {
        row.techs = Some(if *pid == 1 { 19 } else { 10 });
    }
    g.board_written();
    assert!(!ai.culture_leader_bars_pact(&g, 0, 1), "too early to tell");
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .techs = Some(20);
    g.board_written();
    assert!(ai.culture_leader_bars_pact(&g, 0, 1));

    let mut duel = board(2);
    duel.handicap_exempt.clear();
    duel.human_seats.insert(1);
    assert_eq!(reads(&mut duel, 20, 0, 60), (false, None), "a duel");
}

#[test]
fn a_science_seat_answers_an_ordinary_culture_leader() {
    let mut g = board(3);
    g.handicap_exempt.clear();
    let reads = |g: &mut Game, first: usize, second: usize, target: Option<VictoryTarget>| {
        race(g, first, second, 50);
        let mut ai = seat();
        ai.victory_target = target;
        (
            ai.culture_leader_bars_pact(g, 0, 1),
            ai.culture_leader_race(g, 0, 1),
        )
    };
    let science = Some(VictoryTarget::Science);
    assert_eq!(reads(&mut g, 3, 0, science), (false, None), "hardly begun");
    assert_eq!(reads(&mut g, 4, 0, science), (true, None));
    assert_eq!(reads(&mut g, 10, 10, science), (true, Some(25)));
    assert_eq!(
        reads(&mut g, 10, 11, science),
        (false, None),
        "it does not lead"
    );
    for other in [
        None,
        Some(VictoryTarget::Culture),
        Some(VictoryTarget::Diplomacy),
    ] {
        assert_eq!(reads(&mut g, 10, 0, other), (false, None), "{other:?}");
    }

    for seats in [4, 6] {
        let mut more = board(seats);
        more.handicap_exempt.clear();
        assert_eq!(reads(&mut more, 10, 0, science), (false, None), "{seats}");
    }

    let mut duel = board(2);
    duel.handicap_exempt.clear();
    tourists(&mut duel, 20, 40);
    let mut ai = seat();
    ai.victory_target = science;
    assert_eq!(ai.culture_leader_race(&duel, 0, 1), None, "a duel");
}

#[test]
fn a_table_answers_an_ordinary_leader_and_free_seats_spare_each_other() {
    use SeatPlan::{Free, PlaysFor, Unknown};
    let named = PlaysFor(VictoryTarget::Science);
    for majors in [3, 4, 6] {
        let mut g = board(majors);
        g.handicap_exempt.clear();
        let seat_beside = |ours: SeatPlan, rival: SeatPlan| {
            let mut ai = seat();
            ai.line_up = vec![Unknown; majors];
            (ai.line_up[0], ai.line_up[1]) = (ours, rival);
            ai
        };
        for (ours, rival, answers) in [
            (named, named, true),
            (named, Free, true),
            (Free, named, true),
            (Free, Unknown, true),
            (Free, Free, false),
        ] {
            let ai = seat_beside(ours, rival);
            // Behind on technologies and civics, as an ordinary leader is.
            for (visiting, pact, war) in [(3, false, None), (4, true, None), (10, true, Some(25))] {
                race(&mut g, visiting, 0, 50);
                let why = format!("{majors}, {ours:?} beside {rival:?}, {visiting}");
                assert_eq!(
                    ai.culture_leader_bars_pact(&g, 0, 1),
                    pact && answers,
                    "{why}"
                );
                assert_eq!(
                    ai.culture_leader_race(&g, 0, 1),
                    war.filter(|_| answers),
                    "{why}"
                );
            }
            race(&mut g, 10, 11, 50);
            assert_eq!(ai.culture_leader_race(&g, 0, 1), None, "it does not lead");
        }
        // One that runs away is no fellow of anybody's.
        race(&mut g, 10, 0, 60);
        let free = seat_beside(Free, Free);
        assert_eq!(free.culture_leader_race(&g, 0, 1), Some(25), "{majors}");
        // The chairs that stand for live rivals keep their rules.
        race(&mut g, 10, 0, 50);
        let mut frozen = seat_beside(named, named);
        frozen.rival_rules_frozen = true;
        assert_eq!(frozen.culture_leader_race(&g, 0, 1), None, "{majors}");
    }
}

#[test]
fn where_nobody_said_who_sits_where_only_the_person_is_answered() {
    let mut g = board(4);
    g.handicap_exempt.clear();
    race(&mut g, 10, 0, 50);
    assert_eq!(seat().culture_leader_race(&g, 0, 1), None);
    g.human_seats = [1].into();
    assert_eq!(seat().culture_leader_race(&g, 0, 1), Some(25));
    assert!(seat().culture_leader_bars_pact(&g, 0, 1));
    assert!(!seat().culture_leader_bars_pact(&g, 0, 2));
}

#[test]
fn the_war_is_opened_kept_and_forgotten() {
    let mut g = board(4);
    tourists(&mut g, 20, 40);
    let mut ai = seat();
    // The host may ask for a denouncement and five turns first.
    for _ in 0..12 {
        g.current = 0;
        if g.is_at_war(0, 1) || !ai.culture_leader_war_opening(&mut g, 0) {
            break;
        }
        g.turn += 5;
    }
    assert!(g.is_at_war(0, 1));
    assert!(!g.is_at_war(0, 2) && !g.is_at_war(0, 3));
    assert!(ai.culture_leader_war_is_kept(&g, 0, 1));
    assert!(ai.no_front_rivals(&g, 0).contains(&1), "no siege is sent");
    let mut caught_up = g.clone();
    caught_up.handicap_exempt.clear();
    race(&mut caught_up, 20, 0, 50);
    assert!(ai.culture_leader_war_is_kept(&caught_up, 0, 1));

    tourists(&mut g, 4, 40);
    assert!(
        !ai.culture_leader_war_is_kept(&g, 0, 1),
        "its race fell back"
    );
    assert_eq!(ai.culture_leader_at_war(&g, 0), Some(1));

    g.at_war.clear();
    g.board_written();
    ai.culture_leader_war_track(&g, 0);
    assert_eq!(ai.culture_leader_war, None);
}

#[test]
fn large_no_barbarians_board_does_not_bar_pacts_from_handicap_bonuses_alone() {
    let mut g = Game::new_full(6, 74, 46, 731_001, 250, 0, false);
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
    // Rival 1 has higher difficulty bonuses (Immortal vs Prince) and 2 foreign
    // tourists, but is NOT leading a runaway Culture race.
    g.turn = 90;
    g.difficulty = "immortal".into();
    g.handicap_exempt = (0..6).filter(|&pid| pid != 1).collect();
    tourists(&mut g, 2, 40);

    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    assert!(
        !ai.culture_leader_bars_pact(&g, 0, 1),
        "large No-Barbarians planning seat does not bar pacts from handicap bonuses alone"
    );

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(
        frozen.culture_leader_bars_pact(&g, 0, 1),
        "frozen rival preserves legacy handicap-bonus pact bar"
    );

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    assert!(
        ai.culture_leader_bars_pact(&with_barbs, 0, 1),
        "Barbarian-active board preserves legacy handicap-bonus pact bar"
    );
}

#[test]
fn large_nobarb_keeps_unchosen_war_with_culture_runaway_unless_actively_sieged() {
    let mut g = Game::new_full(8, 84, 54, 731_201, 250, 0, false);
    g.base_ruleset = crate::setup::BaseRuleset::Bbg;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let home = g.found_city_for(0, (8, 12), None);
    let _rival_city = g.found_city_for(1, (40, 12), None);
    for pid in 2..8 {
        g.found_city_for(pid, (12 + pid as i32 * 8, 30), None);
    }
    for other in 1..8 {
        g.record_contact(0, other);
    }
    g.turn = 115;
    g.world_era = 4;
    g.at_war.insert((0, 1));
    tourists(&mut g, 65, 100);

    // Live seat in an unchosen war (self.culture_leader_war == None) refuses peace.
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.set_keeps_its_assignment();
    assert_eq!(ai.culture_leader_war, None);
    assert!(
        ai.culture_leader_war_is_kept(&g, 0, 1),
        "large No-Barbarians live seat keeps unchosen war against >=60% Culture runaway"
    );

    // If the Culture rival is actively sieging a damaged city of ours, survival peace is allowed.
    let mut sieged = g.clone();
    sieged.cities.get_mut(&home).unwrap().hp = 140;
    sieged.spawn_test_unit("musketman", 1, (10, 12));
    sieged.board_written();
    assert!(
        !ai.culture_leader_war_is_kept(&sieged, 0, 1),
        "survival peace allowed when Culture runaway is actively sieging our damaged city"
    );

    // Leading Culture seat does not lock war against a rival behind it in Culture.
    let cul_ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let mut leading = g.clone();
    Arc::make_mut(&mut leading.observed_public_empire_stats)
        .entry(0)
        .or_default()
        .foreign_tourists = Some(80);
    leading.board_written();
    assert!(
        !cul_ai.culture_leader_war_is_kept(&leading, 0, 1),
        "leading Culture seat keeps peace available against a trailing Culture rival"
    );

    // Frozen rival and Barbarian-active boards preserve pre-fix behavior.
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(
        !frozen.culture_leader_war_is_kept(&g, 0, 1),
        "frozen rival preserves legacy unchosen-war behavior"
    );
    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(8);
    assert!(
        !ai.culture_leader_war_is_kept(&with_barbs, 0, 1),
        "Barbarian-active board preserves legacy unchosen-war behavior"
    );
}

#[test]
fn large_nobarb_bbg_bars_pacts_and_open_borders_with_early_renaissance_culture_snowball() {
    let mut g = Game::new_full(8, 84, 54, 731_202, 250, 0, false);
    g.base_ruleset = crate::setup::BaseRuleset::Bbg;
    for pid in 0..8 {
        if g.player_city_ids(pid).is_empty() {
            g.found_city_for(pid, (8 + pid as i32 * 8, 16), None);
        }
        if pid > 0 {
            g.record_contact(0, pid);
        }
    }
    g.turn = 88;
    g.world_era = 3;
    // Matches Series 5 Game 4 t88 Mapuche (8/44 = 18%, below old 12-tourist / 20% bar).
    tourists(&mut g, 8, 44);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.set_keeps_its_assignment();
    assert!(
        ai.culture_leader_bars_pact(&g, 0, 1),
        "large No-Barbarians BBG seat bars pacts at Renaissance 8/44 (18%)"
    );

    // Incoming Open Borders from that Renaissance Culture snowball is also rejected.
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: 88,
    };
    let ob_offer = crate::game::DiplomaticDeal {
        id: 1,
        from: 1,
        to: 0,
        give_gold: 10.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: true,
        friendship: false,
        peace: false,
        alliance: None,
        joint_war_target: None,
        promise: None,
        demand: false,
        trade: None,
        expires: 90,
    };
    assert!(
        ai.incoming_deal_value(&g, 0, &ob_offer, &plan) < 0.0,
        "non-Culture BBG seat rejects incoming Open Borders from early Renaissance Culture snowball"
    );

    // Earlier era (Medieval) or tiny tourist count still allows protective friendships.
    let mut early = g.clone();
    early.world_era = 2;
    assert!(
        !ai.culture_leader_bars_pact(&early, 0, 1),
        "Medieval era still allows protective friendships and Research Alliances"
    );
    let mut tiny = g.clone();
    tourists(&mut tiny, 4, 44);
    assert!(
        !ai.culture_leader_bars_pact(&tiny, 0, 1),
        "below 6 foreign tourists still allows protective friendships"
    );

    // Stock GS and Barbarian-active boards stay unchanged.
    let mut stock = g.clone();
    stock.base_ruleset = crate::setup::BaseRuleset::Civ6;
    assert!(
        !ai.culture_leader_bars_pact(&stock, 0, 1),
        "stock Gathering Storm preserves pre-fix pact threshold"
    );
    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(8);
    assert!(
        !ai.culture_leader_bars_pact(&with_barbs, 0, 1),
        "Barbarian-active board preserves pre-fix pact threshold"
    );
}

#[test]
fn large_nobarb_non_culture_cultural_alliance_prefers_low_tourism_friend() {
    let mut g = Game::new_full(8, 84, 54, 731_203, 250, 0, false);
    g.base_ruleset = crate::setup::BaseRuleset::Bbg;
    for pid in 0..8 {
        if g.player_city_ids(pid).is_empty() {
            g.found_city_for(pid, (8 + pid as i32 * 8, 16), None);
        }
        if pid > 0 {
            g.record_contact(0, pid);
        }
        g.players[pid].civics.insert(crate::name!("civil_service"));
        g.players[pid].civics.insert(crate::name!("early_empire"));
    }
    g.turn = 90;
    g.world_era = 2;
    // Already hold Research + Economic alliances with seats 3 and 4, leaving
    // Cultural Alliance open for friends 1 (high-tourism rival) and 2 (quiet friend).
    g.players[0].alliances.insert(
        3,
        crate::game::AllianceState {
            kind: "research".into(),
            level: 1,
            points: 0.0,
            ends: 120,
        },
    );
    g.players[0].alliances.insert(
        4,
        crate::game::AllianceState {
            kind: "economic".into(),
            level: 1,
            points: 0.0,
            ends: 120,
        },
    );
    for partner in [1, 2] {
        g.players[0].friends_until.insert(partner, 120);
        g.players[partner].friends_until.insert(0, 120);
    }
    // Seat 1 has much higher public Tourism/turn than quiet friend 2 while
    // staying below the Medieval pact bar.
    std::sync::Arc::make_mut(&mut g.observed_tourism_per_turn).insert(1, 30.0);
    std::sync::Arc::make_mut(&mut g.observed_tourism_per_turn).insert(2, 2.0);
    assert!(
        g.tourism_per_turn(1) > g.tourism_per_turn(2),
        "seat 1 should have higher Tourism per turn than quiet friend 2"
    );

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: 90,
    };
    ai.propose_strategic_alliance(&mut g, 0, &plan, None);
    let cultural_partner = g
        .pending_deals
        .iter()
        .find(|deal| deal.from == 0 && deal.alliance.as_deref() == Some("cultural"))
        .map(|deal| deal.to);
    assert_eq!(
        cultural_partner,
        Some(2),
        "non-Culture Science seat should pick quiet friend 2 over high-Tourism friend 1 for secondary Cultural Alliance"
    );
}

#[test]
fn a_crusader_opens_no_war_over_the_culture_race_of_a_person() {
    let mut g = board(4);
    tourists(&mut g, 30, 40);
    g.human_seats = [1].into();
    g.victory_conditions.religious = true;
    let mut ai = seat();
    ai.victory_target = Some(VictoryTarget::Religion);
    assert_eq!(ai.culture_leader_race(&g, 0, 1), Some(75), "no faith yet");
    g.players[0].religion = Some("Islam".into());
    assert!(ai.converts_a_person(&g, 0, 1));
    assert_eq!(ai.culture_leader_race(&g, 0, 1), None);
    assert!(
        !ai.culture_leader_bars_pact(&g, 0, 1),
        "they may be friends"
    );
    // The seats beside it fight, and it fights a computer.
    assert_eq!(seat().culture_leader_race(&g, 0, 1), Some(75));
    g.human_seats.clear();
    assert_eq!(ai.culture_leader_race(&g, 0, 1), Some(75));
}

#[test]
fn a_missing_domestic_count_does_not_promote_a_trailing_contender() {
    let mut g = board(4);
    tourists(&mut g, 64, 86);
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    let first = stats.get_mut(&1).unwrap();
    first.domestic_tourists = Some(214);
    first.culture_tourists_required = Some(99);
    let second = stats.get_mut(&2).unwrap();
    second.foreign_tourists = Some(150);
    second.culture_tourists_required = Some(215);
    stats.get_mut(&3).unwrap().domestic_tourists = None;
    g.board_written();

    // World Rankings still gives the target set by the missing 98 at home.
    assert!(!AdvancedAi::leads_the_culture_race(&g, 1));
    assert!(AdvancedAi::leads_the_culture_race(&g, 2));
    assert_eq!(AdvancedAi::culture_race_percent(&g, 1), 65);

    // With neither reading, fall back to the strongest visible defense.
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    stats.get_mut(&1).unwrap().culture_tourists_required = None;
    g.board_written();
    assert_eq!(AdvancedAi::culture_race_percent(&g, 1), 74);
    assert!(AdvancedAi::leads_the_culture_race(&g, 1));

    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&3)
        .unwrap()
        .domestic_tourists = Some(98);
    g.board_written();
    assert!(!AdvancedAi::leads_the_culture_race(&g, 1));
}

fn theater_defender() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.line_up = vec![SeatPlan::Unknown; 4];
    ai.enable_adaptive_early_victory();
    ai.enable_culture_seat_theater_first_2();
    ai.enable_culture_theater_buildings_pass_the_claims();
    ai
}

fn visiting_leader(majors: usize, visiting: usize, home: usize) -> Game {
    let mut g = board(majors);
    tourists(&mut g, visiting, 40);
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .domestic_tourists = Some(home);
    g.board_written();
    g
}

#[test]
fn a_clear_culture_lead_opens_theaters_before_war() {
    let ai = theater_defender();
    let mut g = visiting_leader(4, 4, 56);
    assert!(ai.needs_theater_chain(&g, 0));
    assert_eq!(ai.culture_leader_race(&g, 0, 1), None);
    assert!(!ai.needs_theater_chain(&visiting_leader(4, 0, 56), 0));
    assert!(!ai.needs_theater_chain(&visiting_leader(4, 4, 55), 0));

    // A narrower lead needs visitors to confirm that the threat is real.
    assert!(!ai.needs_theater_chain(&visiting_leader(4, 3, 56), 0));
    assert!(!ai.needs_theater_chain(&visiting_leader(4, 1, 79), 0));
    assert!(ai.needs_theater_chain(&visiting_leader(4, 1, 80), 0));
    assert!(!ai.needs_theater_chain(&visiting_leader(4, 0, 80), 0));

    // A met, better-placed defender sets the comparison for every other seat.
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(2)
        .or_default()
        .domestic_tourists = Some(48);
    g.board_written();
    assert!(!ai.needs_theater_chain(&g, 0));
    g.players[0].met.remove(&2);
    assert!(ai.needs_theater_chain(&g, 0));
    g.players[0].met.remove(&1);
    assert!(!ai.needs_theater_chain(&g, 0));
}

#[test]
fn a_small_or_eliminated_rival_does_not_start_a_district_race() {
    let mut g = board(4);
    tourists(&mut g, 4, 5);
    let ai = theater_defender();
    for count in [11, 12] {
        Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(1)
            .or_default()
            .domestic_tourists = Some(count);
        g.board_written();
        assert_eq!(ai.needs_theater_chain(&g, 0), count == 12);
    }
    g.players[1].alive = false;
    g.board_written();
    assert!(!ai.needs_theater_chain(&g, 0));
}

#[test]
fn only_the_planning_free_for_all_extends_theater_claims() {
    let ai = theater_defender();
    let mut g = visiting_leader(4, 4, 80);
    assert!(ai.needs_theater_chain(&g, 0));
    assert!(!ai.needs_theater_chain(&visiting_leader(2, 4, 80), 0));
    let mut free = theater_defender();
    free.line_up = vec![SeatPlan::Free; 4];
    assert!(!free.needs_theater_chain(&g, 0));
    free.line_up.clear();
    assert!(!free.needs_theater_chain(&g, 0));
    let mut person = g.clone();
    person.human_seats.insert(1);
    assert!(free.needs_theater_chain(&person, 0));
    let mut live = theater_defender();
    live.set_keeps_its_assignment();
    assert!(!live.needs_theater_chain(&g, 0));
    let mut frozen = theater_defender();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.needs_theater_chain(&g, 0));
    let mut off = theater_defender();
    off.disable_adaptive_early_victory();
    assert!(!off.needs_theater_chain(&g, 0));

    let mut team = g.clone();
    team.players[0].team = Some(0);
    team.players[2].team = Some(0);
    assert!(!ai.needs_theater_chain(&team, 0));
    let mut bbg = g.clone();
    bbg.base_ruleset = crate::setup::BaseRuleset::Bbg;
    assert!(!ai.needs_theater_chain(&bbg, 0));
    g.victory_conditions.culture = false;
    assert!(!ai.needs_theater_chain(&g, 0));
}

#[test]
fn a_defender_keeps_the_campus_limit_even_after_flight() {
    let mut g = visiting_leader(4, 4, 80);
    let ai = theater_defender();
    g.players[0].civ = "Gran Colombia".into();
    g.players[0].civics.insert(crate::name!("drama_poetry"));
    for tech in [
        "writing",
        "mining",
        "irrigation",
        "bronze_working",
        "flight",
    ] {
        g.players[0].techs.insert(crate::name::Name::new(tech));
    }
    for pos in [(4, 14), (11, 14), (18, 14)] {
        g.found_city_for(0, pos, None);
    }
    let cities = g.player_city_ids(0);
    for &cid in &cities {
        g.cities.get_mut(&cid).unwrap().pop = 7;
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                production: 20.0,
                ..Default::default()
            },
        );
    }
    g.board_written();
    let mut plan = ai.assess(&g, 0);
    let first = cities[0];
    plan.threatened_city = Some(first);
    let queued = |game: &Game| {
        cities
            .iter()
            .filter(|cid| matches!(game.cities[cid].queue.first(),
                Some(Item::District { district, .. }) if game.district_family(*district) == "theater_square"))
            .count()
    };
    assert!(cities
        .iter()
        .all(|&cid| BasicAi::first_theater_item(&g, 0, cid).is_some()));
    ai.claim_culture_theaters(&mut g, 0, &plan);
    assert!(g.cities[&first].queue.is_empty());
    assert_eq!(queued(&g), 1);
    let mut experimental = ai.clone();
    experimental.enable_culture_theaters_lead_the_campuses();
    experimental.claim_culture_theaters(&mut g, 0, &plan);
    assert_eq!(queued(&g), 1, "only a Culture attacker can lift the limit");
    for &cid in &cities[..2] {
        crate::game::install_test_district(&mut g, cid, "campus");
    }
    ai.claim_culture_theaters(&mut g, 0, &plan);
    assert_eq!(queued(&g), 2);
    assert!(g.cities[&first].queue.is_empty());
    assert_eq!(ai.active_victory_target(&g), Some(VictoryTarget::Science));
    let mut attack = AdvancedAi::targeting(VictoryTarget::Culture);
    attack.enable_culture_seat_theater_first_2();
    attack.claim_culture_theaters(&mut g, 0, &plan);
    assert_eq!(queued(&g), 3);
}
