use super::super::*;
use super::{UNCHOSEN_WAR_OURS_TURNS, UNCHOSEN_WAR_PEACE_AGE};

/// Two majors in contact and at peace, each with a capital, at turn 30, and
/// a plan that still wants four cities.
fn two_majors() -> (Game, StrategicPlan) {
    let mut g = Game::new_full(2, 24, 16, 7_971, 300, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
    }
    g.record_contact(0, 1);
    g.turn = 30;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    (g, plan)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_unchosen_war_takes_the_first_peace();
    ai
}

/// One frame of observation at the board's turn, then `turns` more turns.
fn watch(ai: &mut AdvancedAi, g: &mut Game, turns: u32) {
    ai.observe_unchosen_wars(g, 0);
    for _ in 0..turns {
        g.turn += 1;
        ai.observe_unchosen_wars(g, 0);
    }
}

#[test]
fn a_war_declared_on_us_is_offered_peace_from_the_host_age() {
    let (mut g, plan) = two_majors();
    let mut ai = armed();
    ai.observe_unchosen_wars(&g, 0);
    g.turn += 1;
    g.at_war.insert((0, 1));
    let declared = g.turn;
    watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE - 1);
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "one turn short of the age the host signs at"
    );
    g.turn += 1;
    ai.observe_unchosen_wars(&g, 0);
    assert_eq!(ai.unchosen_war_peace_since(&g, 0, 1, &plan), Some(declared));
    assert_eq!(
        AdvancedAi::targeting(VictoryTarget::Domination).unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "off"
    );
}

#[test]
fn a_war_this_seat_declared_is_not_offered() {
    let (mut g, plan) = two_majors();
    let mut ai = armed();
    ai.observe_unchosen_wars(&g, 0);
    let start = g.log.len();
    g.log.push(0, Action::DeclareWar { player: 1 });
    g.at_war.insert((0, 1));
    ai.note_frame_declarations(&g, 0, start);
    g.turn += 1;
    watch(
        &mut ai,
        &mut g,
        UNCHOSEN_WAR_PEACE_AGE + UNCHOSEN_WAR_OURS_TURNS,
    );
    assert_eq!(ai.unchosen_war_peace_since(&g, 0, 1, &plan), None);
}

#[test]
fn a_war_already_running_when_the_record_began_is_never_counted() {
    let (mut g, plan) = two_majors();
    g.at_war.insert((0, 1));
    let mut ai = armed();
    watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE + 2);
    assert_eq!(ai.unchosen_war_peace_since(&g, 0, 1, &plan), None);
}

#[test]
fn the_offer_stands_down_once_the_empire_is_built_or_the_war_ends() {
    let (mut g, mut plan) = two_majors();
    let mut ai = armed();
    ai.observe_unchosen_wars(&g, 0);
    g.turn += 1;
    g.at_war.insert((0, 1));
    watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE);
    assert!(ai.unchosen_war_peace_since(&g, 0, 1, &plan).is_some());
    plan.desired_cities = g.player_city_ids(0).len();
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "the plan holds every city it wants"
    );
    plan.desired_cities = 4;
    g.at_war.remove(&(0, 1));
    ai.observe_unchosen_wars(&g, 0);
    g.at_war.insert((0, 1));
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "a war that ended starts its count again"
    );
}

#[test]
fn a_war_our_roster_can_win_is_kept() {
    let (mut g, plan) = two_majors();
    let mut ai = armed();
    ai.observe_unchosen_wars(&g, 0);
    g.turn += 1;
    g.at_war.insert((0, 1));
    watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE);
    assert!(ai.unchosen_war_peace_since(&g, 0, 1, &plan).is_some());
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    for _ in 0..24 {
        g.spawn_test_unit("swordsman", 0, home);
    }
    assert!(
        ai.war_policy_siege_against(&g, 0, 1).0,
        "fixture: the roster meets the bill"
    );
    assert_eq!(ai.unchosen_war_peace_since(&g, 0, 1, &plan), None);
}

#[test]
fn a_stronger_second_front_releases_only_the_siege_on_paper() {
    use std::sync::Arc;

    let mut g = Game::new_full(3, 40, 24, 373200, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.found_city_for(0, (8, 10), None);
    let target = g.found_city_for(1, (20, 10), None);
    g.found_city_for(2, (30, 10), None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.turn = 40;
    let mut ai = armed();
    let journal = crate::reasoning::Journal::recording();
    ai.base.attach_journal(journal.handle());
    journal.begin_turn(g.turn, 0);
    ai.observe_unchosen_wars(&g, 0);
    let mut plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 10,
        assessed_turn: g.turn,
    };
    g.turn += 1;
    g.at_war.insert((0, 1));
    let declared = g.turn;
    watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE);
    for _ in 0..24 {
        g.spawn_test_unit("swordsman", 0, (8, 10));
    }
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 1400.0), (1, 900.0), (2, 2500.0)]);
    assert!(ai.war_policy_siege_against(&g, 0, 1).0);
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "the larger neighbour is at peace"
    );
    g.at_war.insert((0, 2));
    ai.observe_unchosen_wars(&g, 0);
    assert_eq!(ai.unchosen_war_peace_since(&g, 0, 1, &plan), Some(declared));
    assert!(journal
        .since(0)
        .thoughts
        .last()
        .unwrap()
        .detail
        .contains("second front"));
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 2, &plan),
        None,
        "the second war is too young"
    );

    let mut minor = g.clone();
    minor.players[2].is_minor = true;
    assert_eq!(ai.unchosen_war_peace_since(&minor, 0, 1, &plan), None);
    let mut peer = g.clone();
    Arc::make_mut(&mut peer.observed_military_power).insert(2, 2000.0);
    assert_eq!(
        ai.unchosen_war_peace_since(&peer, 0, 1, &plan),
        None,
        "exactly 70 percent"
    );

    plan.strategy = GrandStrategy::Conquest;
    plan.target_player = Some(1);
    plan.target_city = Some(target);
    g.spawn_test_unit("swordsman", 0, (19, 10));
    ai.observe_domination_siege_milestones(&g, 0);
    g.turn += 1;
    g.cities.get_mut(&target).unwrap().hp = 100;
    ai.observe_domination_siege_milestones(&g, 0);
    assert!(ai.domination_siege_is_progressing(&g, 0, 1, &plan));
    assert_eq!(ai.unchosen_war_peace_since(&g, 0, 1, &plan), None);
}

/// `UNCHOSEN_SIEGE_KEEP_RATIO`: the same roster that keeps a war against a
/// weaker aggressor does not keep one against an aggressor it stands under
/// 0.7 of; at 0.7 or more the siege still keeps the war.
#[test]
fn a_feasible_siege_is_not_kept_against_a_stronger_aggressor() {
    use super::UNCHOSEN_SIEGE_KEEP_RATIO;
    let (mut g, plan) = two_majors();
    let mut ai = armed();
    let journal = crate::reasoning::Journal::recording();
    ai.base.attach_journal(journal.handle());
    journal.begin_turn(g.turn, 0);
    ai.observe_unchosen_wars(&g, 0);
    g.turn += 1;
    g.at_war.insert((0, 1));
    let declared = g.turn;
    watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE);
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    for _ in 0..24 {
        g.spawn_test_unit("swordsman", 0, home);
    }
    assert!(
        ai.war_policy_siege_against(&g, 0, 1).0,
        "fixture: the roster meets the bill"
    );
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "we out-gun the aggressor: the siege keeps the war"
    );
    // The aggressor musters far from the city the bill is read off, so the
    // bill stands and only the power ratio moves.
    let capital = g.cities[&g.player_city_ids(1)[0]].pos;
    let muster = g
        .wdisk(capital, 24)
        .into_iter()
        .filter(|pos| {
            g.map
                .get(*pos)
                .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        })
        .max_by_key(|pos| (g.wdist(*pos, capital).min(g.wdist(*pos, home)), *pos))
        .expect("land away from both capitals");
    while g.military_power(0) >= g.military_power(1) * UNCHOSEN_SIEGE_KEEP_RATIO {
        assert_eq!(
            ai.unchosen_war_peace_since(&g, 0, 1, &plan),
            None,
            "at 0.7 of the aggressor's power or more the siege still keeps the war"
        );
        g.spawn_test_unit("swordsman", 1, muster);
    }
    assert!(
        ai.war_policy_siege_against(&g, 0, 1).0,
        "fixture: the siege still reads feasible on paper"
    );
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        Some(declared),
        "under 0.7 of the aggressor's power the paper siege does not keep the war"
    );
    let trace = journal.since(0);
    let detail = &trace.thoughts.last().unwrap().detail;
    assert!(
        detail.contains("eligible: a siege reads feasible"),
        "{detail}"
    );
    assert!(detail.contains("does not keep the war"), "{detail}");
}

/// A war record opened this turn (what a blow does on a live frame's fresh
/// board) restarts the simulator's minimum, and off a live frame that still
/// holds the offer. On a live frame the seat's own record is the clock: the
/// offer stands, and only a war younger than the host's minimum by that
/// record waits.
#[test]
fn a_record_opened_this_frame_does_not_restart_the_host_minimum_on_a_live_frame() {
    use super::PEACE_HOST_MINIMUM_STANDARD;
    let (mut g, plan) = two_majors();
    let mut ai = armed();
    ai.observe_unchosen_wars(&g, 0);
    g.turn += 1;
    g.at_war.insert((0, 1));
    let declared = g.turn;
    let minimum = g.standard_duration(PEACE_HOST_MINIMUM_STANDARD);
    watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE.max(minimum) + 20);
    assert_eq!(g.peace_available_at(0, 1), None, "fixture: no war record");
    assert_eq!(ai.unchosen_war_peace_since(&g, 0, 1, &plan), Some(declared));
    g.sync_war_log();
    assert!(
        g.peace_available_at(0, 1).is_some(),
        "fixture: the record opened this turn reads the war as too young"
    );
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "off a live frame the simulator's record is read as before"
    );
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    std::sync::Arc::make_mut(&mut g.host_observed).insert(home);
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        Some(declared),
        "on a live frame the seat's own record says the minimum passed long ago"
    );
    // By the seat's own record a young war still waits on a live frame.
    let (mut young, plan) = two_majors();
    let mut ai = armed();
    std::sync::Arc::make_mut(&mut young.host_observed).insert(home);
    ai.observe_unchosen_wars(&young, 0);
    young.turn += 1;
    young.at_war.insert((0, 1));
    let declared = young.turn;
    watch(&mut ai, &mut young, UNCHOSEN_WAR_PEACE_AGE.max(minimum) - 1);
    assert_eq!(
        ai.unchosen_war_peace_since(&young, 0, 1, &plan),
        None,
        "one turn short by the seat's own record"
    );
    watch(&mut ai, &mut young, 1);
    assert_eq!(
        ai.unchosen_war_peace_since(&young, 0, 1, &plan),
        Some(declared)
    );
}

/// Native 151911's journal had enough paper strength but no staged units: a
/// Science seat asks for peace there, and only the frozen rivals keep the war.
#[test]
fn paper_feasibility_does_not_veto_science_peace() {
    let (mut g, plan) = two_majors();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_unchosen_war_takes_the_first_peace();
    let journal = crate::reasoning::Journal::recording();
    ai.base.attach_journal(journal.handle());
    journal.begin_turn(g.turn, 0);
    ai.observe_unchosen_wars(&g, 0);
    g.turn += 1;
    g.at_war.insert((0, 1));
    watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE);
    assert!(ai.unchosen_war_peace_since(&g, 0, 1, &plan).is_some());
    assert!(journal
        .since(0)
        .thoughts
        .last()
        .unwrap()
        .detail
        .contains("eligible"));
    let target = g.cities[&g.player_city_ids(1)[0]].pos;
    let distant = g
        .wdisk(target, 24)
        .into_iter()
        .filter(|pos| {
            g.map
                .get(*pos)
                .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        })
        .max_by_key(|pos| (g.wdist(*pos, target), *pos))
        .expect("distant land");
    assert!(g.wdist(distant, target) > 10);
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    for _ in 0..24 {
        g.spawn_test_unit("swordsman", 0, distant);
    }
    assert!(ai.staged_campaign_units(&g, 0, 1, target).is_empty());
    let (feasible, bill, roster) = ai.war_policy_siege_against(&g, 0, 1);
    assert!(feasible && roster >= bill);
    assert!(ai.unchosen_war_peace_since(&g, 0, 1, &plan).is_some());
    ai.set_rival_rules_frozen();
    assert_eq!(ai.unchosen_war_peace_since(&g, 0, 1, &plan), None);
    let trace = journal.since(0);
    let detail = &trace.thoughts.last().unwrap().detail;
    assert!(detail.contains("whole-roster siege feasibility"));
    assert!(detail.contains("cities 1/4"));
}

#[test]
fn the_gene_ships_off_and_is_registered() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "unchosen-war-takes-the-first-peace",
        |ai| ai.unchosen_war_takes_the_first_peace,
    );
    let (mut g, _) = two_majors();
    let mut ai = AdvancedAi::new();
    ai.observe_unchosen_wars(&g, 0);
    g.at_war.insert((0, 1));
    ai.observe_unchosen_wars(&g, 0);
    assert!(ai.unchosen_war_since.is_empty(), "off, nothing is recorded");
}

/// `peace-waits-for-the-host-minimum`: a war declared on us holds every
/// offer until the host's minimum war length, then releases it; a war we
/// declared, one already running when the record began, and the gene off
/// never hold. It records on its own, without the first-peace gene.
#[test]
fn peace_waits_for_the_host_minimum() {
    use super::PEACE_HOST_MINIMUM_STANDARD;
    super::super::test_support::opt_in_off_in_both_controllers(
        "peace-waits-for-the-host-minimum",
        |ai| ai.peace_waits_for_the_host_minimum,
    );
    let (mut g, _) = two_majors();
    let minimum = g.standard_duration(PEACE_HOST_MINIMUM_STANDARD);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_peace_waits_for_the_host_minimum();
    let off = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(ai.young_war_peace_waits(&g, 0, 1), None, "at peace");
    ai.observe_unchosen_wars(&g, 0);
    g.turn += 1;
    g.at_war.insert((0, 1));
    for age in 0..minimum {
        ai.observe_unchosen_wars(&g, 0);
        assert_eq!(ai.young_war_peace_waits(&g, 0, 1), Some(age));
        assert_eq!(off.young_war_peace_waits(&g, 0, 1), None, "off");
        g.turn += 1;
    }
    ai.observe_unchosen_wars(&g, 0);
    assert_eq!(
        ai.young_war_peace_waits(&g, 0, 1),
        None,
        "the host signs from here"
    );

    let (mut ours, _) = two_majors();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_peace_waits_for_the_host_minimum();
    ai.observe_unchosen_wars(&ours, 0);
    let start = ours.log.len();
    ours.log.push(0, Action::DeclareWar { player: 1 });
    ours.at_war.insert((0, 1));
    ai.note_frame_declarations(&ours, 0, start);
    ours.turn += 1;
    ai.observe_unchosen_wars(&ours, 0);
    assert_eq!(ai.young_war_peace_waits(&ours, 0, 1), None, "our own war");

    let (mut running, _) = two_majors();
    running.at_war.insert((0, 1));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_peace_waits_for_the_host_minimum();
    ai.observe_unchosen_wars(&running, 0);
    assert_eq!(
        ai.young_war_peace_waits(&running, 0, 1),
        None,
        "already running"
    );
}

#[test]
fn peaceful_culture_seat_offers_early_peace_despite_city_count_or_paper_siege() {
    let (mut g, mut plan) = two_majors();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_unchosen_war_takes_the_first_peace();
    ai.observe_unchosen_wars(&g, 0);
    g.turn += 1;
    g.at_war.insert((0, 1));
    let declared = g.turn;
    watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE);

    // Even when holding desired_cities and a paper-feasible roster, an unchosen
    // war on a Culture seat (not a counter-war Conquest target) still offers peace.
    plan.desired_cities = g.player_city_ids(0).len();
    plan.strategy = GrandStrategy::Culture;
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    for _ in 0..24 {
        g.spawn_test_unit("swordsman", 0, home);
    }
    assert!(ai.war_policy_siege_against(&g, 0, 1).0);
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        Some(declared),
        "a peaceful Culture seat does not prolong an unchosen war"
    );

    // An explicit counter-war targeting this rival still keeps the war.
    plan.strategy = GrandStrategy::Conquest;
    plan.target_player = Some(1);
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "an intentional counter-war against the rival still withholds early peace"
    );
}

#[test]
fn peaceful_religion_seat_offers_early_peace_despite_city_count_or_paper_siege() {
    let (mut g, mut plan) = two_majors();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_unchosen_war_takes_the_first_peace();
    ai.observe_unchosen_wars(&g, 0);
    g.turn += 1;
    g.at_war.insert((0, 1));
    let declared = g.turn;
    watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE);

    // Hotseat rhai5-match-20261217T051110Z: the Religion seat held its
    // planned city count while a rival's war kept its spreaders out.
    plan.desired_cities = g.player_city_ids(0).len();
    plan.strategy = GrandStrategy::Religion;
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    for _ in 0..24 {
        g.spawn_test_unit("swordsman", 0, home);
    }
    assert!(ai.war_policy_siege_against(&g, 0, 1).0);
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        Some(declared),
        "a Religion seat does not prolong a war a rival chose"
    );

    // The live seat read Recovery with the aggressor as its campaign
    // target; that is no counter-war, so the offer still goes.
    plan.strategy = GrandStrategy::Recovery;
    plan.target_player = Some(1);
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        Some(declared),
        "a Recovery plan aimed at the aggressor does not keep the war"
    );

    // An explicit counter-war targeting this rival still keeps the war.
    plan.strategy = GrandStrategy::Conquest;
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "an intentional counter-war against the rival still withholds early peace"
    );
}

#[test]
fn science_and_diplomacy_seats_ask_whatever_their_city_count() {
    for target in [VictoryTarget::Science, VictoryTarget::Diplomacy] {
        let (mut g, mut plan) = two_majors();
        let mut ai = AdvancedAi::targeting(target);
        ai.enable_unchosen_war_takes_the_first_peace();
        ai.observe_unchosen_wars(&g, 0);
        g.turn += 1;
        g.at_war.insert((0, 1));
        let declared = g.turn;
        watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE);
        plan.desired_cities = g.player_city_ids(0).len();
        plan.strategy = GrandStrategy::Science;
        assert_eq!(
            ai.unchosen_war_peace_since(&g, 0, 1, &plan),
            Some(declared),
            "{target:?}"
        );

        plan.strategy = GrandStrategy::Conquest;
        plan.target_player = Some(1);
        assert_eq!(
            ai.unchosen_war_peace_since(&g, 0, 1, &plan),
            None,
            "{target:?}: a counter-war of our own choosing is kept"
        );
    }
}

#[test]
fn outgunned_planning_science_seat_at_city_cap_still_offers_early_peace_with_frozen_parity() {
    let (mut g, mut plan) = two_majors();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_unchosen_war_takes_the_first_peace();
    ai.observe_unchosen_wars(&g, 0);
    g.turn += 1;
    g.at_war.insert((0, 1));
    let declared = g.turn;
    watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE);

    let rival_home = g.cities[&g.player_city_ids(1)[0]].pos;
    for _ in 0..8 {
        g.spawn_test_unit("knight", 1, rival_home);
    }
    plan.desired_cities = g.player_city_ids(0).len();
    plan.strategy = GrandStrategy::Science;
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        Some(declared),
        "outgunned planning Science seat at planned city count offers early peace"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "frozen rival preserves legacy city-count block"
    );
}

#[test]
fn counter_attacking_science_seat_finishes_breached_rival_city_before_offering_peace() {
    let (mut g, mut plan) = two_majors();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_unchosen_war_takes_the_first_peace();
    ai.observe_unchosen_wars(&g, 0);
    g.turn += 1;
    g.at_war.insert((0, 1));
    let declared = g.turn;
    watch(&mut ai, &mut g, UNCHOSEN_WAR_PEACE_AGE);

    let rival_cid = g.player_city_ids(1)[0];
    let rival_pos = g.cities[&rival_cid].pos;
    g.players[0].explored.insert(rival_pos);
    g.players[0].turn_visible.insert(rival_pos);
    g.cities.get_mut(&rival_cid).unwrap().wall_hp = 0;
    g.cities.get_mut(&rival_cid).unwrap().hp = 55;
    let stand = g
        .nbrs(rival_pos)
        .into_iter()
        .find(|p| g.map.get(*p).is_some_and(|t| !g.rules.is_water(t)))
        .unwrap();
    for _ in 0..3 {
        g.spawn_test_unit("knight", 0, stand);
    }
    plan.desired_cities = g.player_city_ids(0).len();
    plan.strategy = GrandStrategy::Science;

    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "planning Science seat holds white peace to finish capturing a breached 55-HP rival city"
    );

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.unchosen_war_peace_since(&g, 0, 1, &plan),
        None,
        "frozen rival also blocks via legacy city-count / feasibility"
    );

    // Once the rival city still has standing walls, white peace resumes immediately.
    g.cities.get_mut(&rival_cid).unwrap().wall_hp = 80;
    assert_eq!(
        ai.unchosen_war_peace_since(&g, 0, 1, &plan),
        Some(declared),
        "walled rival city does not block Science seat white peace"
    );
}
