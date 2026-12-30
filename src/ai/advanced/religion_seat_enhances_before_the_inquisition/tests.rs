use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

const FAITH: &str = "Our Faith";

/// A founder's capital following its own faith, the religion holding its
/// founding pair of beliefs, and one unspent Apostle of it on the capital.
fn board() -> (Game, u32) {
    let mut game = Game::new_full(2, 30, 18, 7_331, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.players[0].religion = Some(FAITH.to_string());
    game.players[0].religion_beliefs.push("tithe".into());
    game.players[0].religion_beliefs.push("work_ethic".into());
    let capital = game.player_city_ids(0)[0];
    follow(&mut game, capital, FAITH);
    let home = game.cities[&capital].pos;
    let uid = game.spawn_unit("apostle", 0, home);
    let charges = game.rules.units[crate::name!("apostle")].charges;
    let unit = game.units.get_mut(&uid).unwrap();
    unit.religion = Some(FAITH.to_string());
    unit.charges = charges;
    unit.moves_left = 2.0;
    (game, uid)
}

/// `cid` follows `faith` alone.
fn follow(game: &mut Game, cid: u32, faith: &str) {
    let city = game.cities.get_mut(&cid).unwrap();
    city.pop = 4;
    city.atheist_pressure = 0.0;
    city.pressure.clear();
    city.pressure.insert(faith.into(), 1000.0);
}

fn religion_seat() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_apostle_evangelizes_unspent();
    ai.enable_religion_seat_enhances_before_the_inquisition();
    ai
}

fn first(ai: &AdvancedAi, game: &Game, uid: u32) -> bool {
    let legal = game.legal_religious_unit_actions(0, uid);
    ai.enhancement_comes_first(game, 0, uid, &legal)
}

#[test]
fn religion_seat_enhances_before_the_inquisition_is_opt_in() {
    opt_in_off_in_both_controllers("religion-seat-enhances-before-the-inquisition", |ai| {
        ai.religion_seat_enhances_before_the_inquisition
    });
}

/// The live shape: every city on our faith, two beliefs held, an unspent
/// Apostle the host offers a belief. The gene sends it to evangelize; off,
/// nothing changes.
#[test]
fn the_apostle_evangelizes_first_while_our_cities_hold_our_faith() {
    let (game, uid) = board();
    let legal = game.legal_religious_unit_actions(0, uid);
    assert!(
        legal
            .iter()
            .any(|action| matches!(action, Action::EvangelizeBelief { unit, .. } if *unit == uid)),
        "fixture: the Apostle is offered a belief"
    );
    assert_eq!(game.religion_belief_count(0), 2);
    assert!(first(&religion_seat(), &game, uid));

    let mut off = religion_seat();
    off.disable_religion_seat_enhances_before_the_inquisition();
    assert!(!first(&off, &game, uid), "off: the old order");
}

/// A rival faith holding a city of ours is the heresy the Inquisition
/// answers: the old order stands. A city of no faith yet is not.
#[test]
fn a_rival_faith_in_our_city_keeps_the_inquisition_first() {
    let (mut game, uid) = board();
    let capital = game.player_city_ids(0)[0];
    follow(&mut game, capital, "Their Faith");
    assert!(!first(&religion_seat(), &game, uid));

    let (mut game, uid) = board();
    let capital = game.player_city_ids(0)[0];
    let city = game.cities.get_mut(&capital).unwrap();
    city.pressure.clear();
    assert_eq!(game.city_religion(&game.cities[&capital]), None);
    assert!(
        first(&religion_seat(), &game, uid),
        "a city with no faith yet is not a heresy"
    );
}

/// Only a Religion seat, only while the religion can take a belief, and only
/// an Apostle that may evangelize (unspent, under
/// `apostle-evangelizes-unspent`).
#[test]
fn only_an_unspent_apostle_of_an_unfinished_religion_on_the_religion_lane() {
    let (game, uid) = board();
    for target in [
        VictoryTarget::Domination,
        VictoryTarget::Diplomacy,
        VictoryTarget::Science,
    ] {
        let mut ai = AdvancedAi::targeting(target);
        ai.enable_apostle_evangelizes_unspent();
        ai.enable_religion_seat_enhances_before_the_inquisition();
        assert!(!first(&ai, &game, uid), "{target:?}");
    }

    let (mut game, uid) = board();
    game.players[0].religion_beliefs.push("holy_order".into());
    game.players[0].religion_beliefs.push("mosque".into());
    assert_eq!(game.religion_belief_count(0), FULL_RELIGION_BELIEFS);
    assert!(
        !first(&religion_seat(), &game, uid),
        "a full religion: the Inquisition"
    );

    let (mut game, uid) = board();
    game.units.get_mut(&uid).unwrap().charges -= 1;
    assert!(
        !first(&religion_seat(), &game, uid),
        "a spent Apostle cannot evangelize"
    );
}

/// The Apostle's turn on the Holy City, with the Inquisition wanted (a rival
/// faith gains on ours there): off, it launches the Inquisition and the
/// religion keeps two beliefs; with the gene it adds a belief and no
/// Inquisition is launched.
#[test]
fn the_apostles_turn_adds_a_belief_instead_of_the_inquisition() {
    let (mut game, uid) = board();
    let capital = game.player_city_ids(0)[0];
    game.players[0].holy_city = Some(capital);
    game.players[0].civics.insert(crate::name!("theology"));
    game.players[1].religion = Some("Their Faith".to_string());
    crate::game::install_test_district(&mut game, capital, "holy_site");
    let city = game.cities.get_mut(&capital).unwrap();
    city.buildings
        .extend([crate::name!("shrine"), crate::name!("temple")]);
    city.pressure.insert("Their Faith".into(), 700.0);
    let launched = |game: &Game| {
        game.players[0]
            .counters
            .get("inquisition")
            .copied()
            .unwrap_or(0)
            > 0
    };
    let mut ai = religion_seat();
    ai.enable_religion_seat_defends_its_faith();
    let mut off = ai.clone();
    off.disable_religion_seat_enhances_before_the_inquisition();

    let mut old = game.clone();
    assert!(off.advanced_religious_step(&mut old, 0, uid, true));
    assert!(launched(&old), "off: the Inquisition first");
    assert_eq!(old.religion_belief_count(0), 2);

    assert!(ai.advanced_religious_step(&mut game, 0, uid, true));
    assert!(!launched(&game), "no Inquisition yet");
    assert_eq!(game.religion_belief_count(0), 3, "a belief is added");
}
