use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::GrandStrategy;

const TAG: &str = "space-person-is-worth-the-wait";
const ENGINEER: &str = "GREAT_PERSON_CLASS_ENGINEER";
const SCIENTIST: &str = "GREAT_PERSON_CLASS_SCIENTIST";

/// Four majors with a city each; nobody offered anything yet.
fn board() -> Game {
    let mut g = Game::new_full(4, 30, 16, 79_104, 200, 1, false);
    for pid in 0..g.players.len() {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| g.units[id].kind == "settler");
        if let Some(uid) = settler {
            let pos = g.units[&uid].pos;
            g.found_city_for(pid, pos, None);
            g.remove_unit(uid);
        }
    }
    g.turn = 190;
    g
}

/// The host offers `individual` (mirror spelling) in `kind`; `due` banks
/// enough points to claim them.
fn offer(g: &mut Game, kind: &str, individual: &str, due: bool) {
    g.players[0]
        .live_great_person_offer_individuals
        .insert(kind.into(), individual.into());
    let points = if due { 1.0e9 } else { 0.0 };
    g.players[0].gpp.insert(kind.into(), points);
}

fn seat(target: VictoryTarget, enabled: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if enabled {
        ai.enable_space_person_is_worth_the_wait();
    }
    ai
}

fn pass(class: &'static str, individual: &str, due: bool) -> SpacePersonWait {
    let choice = if due {
        UnwantedPerson::Pass
    } else {
        UnwantedPerson::Hold
    };
    (
        class,
        format!("GREAT_PERSON_INDIVIDUAL_{individual}"),
        choice,
    )
}

#[test]
fn space_person_is_worth_the_wait_is_opt_in() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.space_person_is_worth_the_wait);
}

/// 182910Z t196: Kenzo Tange offered with the claim due, von Braun still to
/// come. Passed; off, nothing.
#[test]
fn tange_before_von_braun_is_passed() {
    let mut g = board();
    offer(&mut g, "engineer", "kenzo_tange", true);
    assert_eq!(
        seat(VictoryTarget::Science, true).space_person_waits(&g, 0),
        vec![pass(ENGINEER, "KENZO_TANGE", true)]
    );
    assert!(seat(VictoryTarget::Science, false)
        .space_person_waits(&g, 0)
        .is_empty());
}

fn shah_offer(due: bool) -> Game {
    let mut g = board();
    offer(&mut g, "engineer", "shah_jahan", due);
    g.players[0].techs.insert(crate::name!("industrialization"));
    let price = g.gp_cost(0, "engineer");
    g.players[0].live_great_person_rival_points = Some(
        [("engineer".to_string(), vec![[price - 1.0, 1.0]])]
            .into_iter()
            .collect(),
    );
    g
}

#[test]
fn science_keeps_points_when_shah_jahan_would_have_no_wonder() {
    let mut ai = seat(VictoryTarget::Science, true);
    let mut g = shah_offer(false);
    assert_eq!(
        ai.space_person_waits(&g, 0),
        vec![pass(ENGINEER, "SHAH_JAHAN", false)]
    );
    offer(&mut g, "engineer", "shah_jahan", true);
    assert_eq!(
        ai.space_person_waits(&g, 0),
        vec![pass(ENGINEER, "SHAH_JAHAN", true)]
    );
    assert!(seat(VictoryTarget::Culture, true)
        .space_person_waits(&g, 0)
        .is_empty());
    assert!(seat(VictoryTarget::Science, false)
        .space_person_waits(&g, 0)
        .is_empty());
    for person in ["sergei_korolev", "wernher_von_braun", "shah_jahan"] {
        offer(&mut g, "engineer", person, true);
        assert!(ai.space_person_waits(&g, 0).is_empty());
    }
}

#[test]
fn a_wonder_anywhere_in_the_players_queues_keeps_the_engineer_available() {
    let mut ai = seat(VictoryTarget::Science, true);
    let mut g = shah_offer(true);
    let city = g.player_city_ids(0)[0];
    let rival = g.player_city_ids(1)[0];
    let wonder = crate::game::Item::Wonder {
        wonder: crate::name!("statue_of_liberty"),
        pos: g.cities[&city].pos,
    };
    g.cities.get_mut(&rival).unwrap().queue = vec![wonder.clone()];
    assert_eq!(
        ai.space_person_waits(&g, 0),
        vec![pass(ENGINEER, "SHAH_JAHAN", true)]
    );
    g.cities.get_mut(&city).unwrap().queue = vec![wonder];
    assert!(ai.space_person_waits(&g, 0).is_empty());
    g.cities.get_mut(&city).unwrap().queue.insert(
        0,
        crate::game::Item::Unit {
            unit: crate::name!("builder"),
        },
    );
    assert!(ai.space_person_waits(&g, 0).is_empty());
}

#[test]
fn no_extra_wait_before_industrialization_or_without_a_nearby_claim() {
    let mut ai = seat(VictoryTarget::Science, true);
    let mut g = shah_offer(true);
    g.players[0]
        .techs
        .remove(&crate::name!("industrialization"));
    assert!(ai.space_person_waits(&g, 0).is_empty());
    g.players[0].techs.insert(crate::name!("industrialization"));
    let price = g.gp_cost(0, "engineer");
    g.players[0].live_great_person_rival_points = Some(
        [("engineer".to_string(), vec![[price - 2.0, 1.0]])]
            .into_iter()
            .collect(),
    );
    assert!(ai.space_person_waits(&g, 0).is_empty());
    g.players[0].live_great_person_rival_points = None;
    assert!(ai.space_person_waits(&g, 0).is_empty());
}

/// Short of the claim the decision stands (the bridge holds the recruit) but
/// is not due, so no reject cost is paid early. Both classes at once.
#[test]
fn both_classes_wait_and_the_pass_waits_for_the_claim() {
    let mut g = board();
    offer(&mut g, "engineer", "john_a_roebling", false);
    offer(&mut g, "scientist", "abdus_salam", true);
    assert_eq!(
        seat(VictoryTarget::Science, true).space_person_waits(&g, 0),
        vec![
            pass(ENGINEER, "JOHN_A_ROEBLING", false),
            pass(SCIENTIST, "ABDUS_SALAM", true),
        ]
    );
}

/// The space people themselves, earlier people (Einstein) and seats not
/// racing Science are untouched.
#[test]
fn space_people_earlier_people_and_other_lanes_are_untouched() {
    let mut g = board();
    offer(&mut g, "engineer", "wernher_von_braun", true);
    offer(&mut g, "scientist", "albert_einstein", true);
    assert!(seat(VictoryTarget::Science, true)
        .space_person_waits(&g, 0)
        .is_empty());

    let mut g = board();
    offer(&mut g, "engineer", "kenzo_tange", true);
    assert!(seat(VictoryTarget::Culture, true)
        .space_person_waits(&g, 0)
        .is_empty());
}

/// Once both space people of the class have been seen leaving the offer
/// there is nothing to wait for: the class's next person is left to the
/// recruit. A frame without the offer neither clears nor marks the memory.
#[test]
fn the_wait_ends_when_both_space_people_are_gone() {
    let mut ai = seat(VictoryTarget::Science, true);
    let mut g = board();

    offer(&mut g, "engineer", "sergei_korolev", false);
    assert!(ai.space_person_waits(&g, 0).is_empty());
    // Korolev claimed by a rival: Jane Drew is offered. Von Braun is still
    // to come, so she is waited out.
    offer(&mut g, "engineer", "jane_drew", true);
    assert_eq!(
        ai.space_person_waits(&g, 0),
        vec![pass(ENGINEER, "JANE_DREW", true)]
    );

    offer(&mut g, "engineer", "wernher_von_braun", false);
    assert!(ai.space_person_waits(&g, 0).is_empty());
    // A frame without the field: von Braun is not marked gone.
    g.players[0].live_great_person_offer_individuals.clear();
    assert!(ai.space_person_waits(&g, 0).is_empty());
    assert!(!ai.space_people_gone.contains("wernher_von_braun"));
    // Von Braun claimed: Joseph Paxton is the class's next, and recruitable.
    offer(&mut g, "engineer", "joseph_paxton", true);
    assert_eq!(ai.waited_space_offer(&g, 0, "engineer"), None);
    assert!(ai.space_person_waits(&g, 0).is_empty());
    assert!(ai.space_people_gone.contains("wernher_von_braun"));
    // The scientists' memory is separate.
    offer(&mut g, "scientist", "mary_leakey", true);
    assert_eq!(
        ai.space_person_waits(&g, 0),
        vec![pass(SCIENTIST, "MARY_LEAKEY", true)]
    );
}

#[test]
fn a_scientist_can_advance_the_launch_before_the_specialists_are_offered() {
    use crate::game::HostResearchQuote;
    let mut g = board();
    let mut ai = seat(VictoryTarget::Science, true);
    offer(&mut g, "scientist", "erwin_schrodinger", true);
    // Without the prices the normal pass stands.
    assert_eq!(
        ai.space_person_waits(&g, 0),
        vec![pass(SCIENTIST, "ERWIN_SCHRODINGER", true)]
    );
    let quote = HostResearchQuote {
        cost: Some(900.0),
        progress: Some(0.0),
    };
    let quotes = g.rules.techs.keys().map(|&tech| (tech, quote)).collect();
    std::sync::Arc::make_mut(&mut g.host_research_quotes).insert(0, quotes);
    assert!(ai.space_person_waits(&g, 0).is_empty());
    // One target in the whole pool is too unlikely on a draw of three.
    let last = crate::name!("satellites");
    std::sync::Arc::make_mut(&mut g.host_research_quotes)
        .get_mut(&0)
        .unwrap()
        .retain(|&tech, _| tech == last);
    assert!(ai.waited_space_offer(&g, 0, "scientist").is_some());
    // Salam reaches it for certain, even when the claim would cost Faith.
    offer(&mut g, "scientist", "abdus_salam", false);
    assert!(ai.space_person_waits(&g, 0).is_empty());
    g.players[0].boosted_techs.insert(last);
    assert_eq!(
        ai.space_person_waits(&g, 0),
        vec![pass(SCIENTIST, "ABDUS_SALAM", false)]
    );
    g.players[0].boosted_techs.remove(&last);
    std::sync::Arc::make_mut(&mut g.host_research_quotes)
        .get_mut(&0)
        .unwrap()
        .get_mut(&last)
        .unwrap()
        .progress = Some(899.0);
    assert!(ai.waited_space_offer(&g, 0, "scientist").is_some());
}

#[test]
fn planning_preserves_the_treasury_until_the_specialist_or_the_end_of_the_wait() {
    for use_faith in [false, true] {
        let mut g = board();
        g.players[0].live_great_person_offers =
            Some(["scientist".to_string()].into_iter().collect());
        let price = g.gp_cost(0, "scientist");
        let funds = if use_faith {
            (0.0, 5_000.0)
        } else {
            (5_000.0, 0.0)
        };
        g.players[0].gold = funds.0;
        g.players[0].faith = funds.1;
        offer(&mut g, "scientist", "janaki_ammal", false);
        g.players[0].gpp.insert("scientist".into(), price - 1.0);
        let mut control = g.clone();
        seat(VictoryTarget::Science, false).advanced_great_people(
            &mut control,
            0,
            GrandStrategy::Science,
        );
        assert_eq!(control.players[0].gp_claimed["scientist"], 1);

        let mut ai = seat(VictoryTarget::Science, true);
        ai.advanced_great_people(&mut g, 0, GrandStrategy::Science);
        assert_eq!((g.players[0].gold, g.players[0].faith), funds);
        assert_eq!(g.players[0].gpp["scientist"], price - 1.0);
        assert_eq!(
            ai.space_person_waits(&g, 0),
            vec![pass(SCIENTIST, "JANAKI_AMMAL", false)]
        );
        for person in ["carl_sagan", "stephanie_kwolek"] {
            offer(&mut g, "scientist", person, false);
            assert!(ai.space_person_waits(&g, 0).is_empty());
            let mut buy = g.clone();
            buy.players[0].gpp.insert("scientist".into(), price - 1.0);
            ai.advanced_great_people(&mut buy, 0, GrandStrategy::Science);
            assert_eq!(buy.players[0].gp_claimed["scientist"], 1);
        }
        // Kwolek left this frame. Planning sees that before the bridge
        // records the replacement.
        offer(&mut g, "scientist", "abdus_salam", false);
        g.players[0].gpp.insert("scientist".into(), price - 1.0);
        ai.advanced_great_people(&mut g, 0, GrandStrategy::Science);
        assert_eq!(g.players[0].gp_claimed["scientist"], 1);
    }
}

/// `rhai5-ffa-20261225T042810Z` t148: Mary Leakey is due and no rival is near
/// her price. Passing would stop the class, so she is claimed.
#[test]
fn a_person_no_rival_can_take_is_claimed() {
    let mut g = board();
    offer(&mut g, "scientist", "mary_leakey", true);
    g.players[0].live_great_person_rival_points = Some(
        [("scientist".to_string(), vec![[0.0, 0.0]])]
            .into_iter()
            .collect(),
    );
    assert_eq!(
        seat(VictoryTarget::Science, true).space_person_waits(&g, 0),
        vec![(
            SCIENTIST,
            "GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY".to_string(),
            UnwantedPerson::Claim
        )]
    );
}

#[test]
fn large_nobarb_adaptive_space_racer_saves_points_for_space_specialists_with_parity() {
    let mut g = Game::new_full(8, 84, 54, 79_112, 250, 0, false);
    g.barb_pid = None;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for pid in 0..8 {
        g.found_city_for(pid, (4 + pid as i32 * 5, 20), None);
    }
    g.turn = 150;
    offer(&mut g, "engineer", "kenzo_tange", true);

    // Uncommitted adaptive seat does not pass on Engineers before committing to
    // the space race.
    let mut uncommitted = AdvancedAi::new();
    assert!(uncommitted.space_person_waits(&g, 0).is_empty());

    // Once committed via a launched space project, the adaptive seat passes on
    // non-space Engineers while von Braun/Korolev remain to come.
    g.players[0]
        .science_projects
        .insert("launch_earth_satellite".to_owned());
    let mut adaptive = AdvancedAi::new();
    assert_eq!(
        adaptive.space_person_waits(&g, 0),
        vec![pass(ENGINEER, "KENZO_TANGE", true)]
    );

    // Barbarian-enabled and frozen-rival boards preserve previous parity.
    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(8);
    assert!(AdvancedAi::new()
        .space_person_waits(&with_barbs, 0)
        .is_empty());
    let mut frozen = AdvancedAi::new();
    frozen.set_rival_rules_frozen();
    assert!(frozen.space_person_waits(&g, 0).is_empty());
}
