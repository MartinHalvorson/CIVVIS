//! Opening dedications on the competitive rules and a player's own view.
use super::super::tests::situation;
use super::*;

const EXODUS: &str = "exodus_of_the_evangelists";

fn founder() -> Game {
    let mut g = situation();
    g.world_era = 1;
    g.players[0].age = "golden".into();
    g.players[0].dedication_choices = 1;
    g.players[0].faith = 320.;
    g.players[0].religion = Some("buddhism".into());
    for id in g.player_city_ids(0) {
        g.cities
            .get_mut(&id)
            .unwrap()
            .pressure
            .insert("buddhism".into(), 1_000.);
    }
    g
}

fn play(g: &mut Game) {
    let v = g.player_decision_view(0);
    let orders = window(&v, 0);
    assert_eq!(orders.len(), v.players[0].dedication_choices);
    for order in orders {
        g.apply(0, &order.action).unwrap();
    }
    assert_eq!(g.players[0].dedication_choices, 0);
}

#[test]
fn a_faith_rich_founder_does_not_take_drums_for_religious_spread() {
    let mut g = founder();
    assert!(g.player_decision_view(0).victory_races(0, 0).religious >= 30.);
    play(&mut g);
    assert!(g.players[0].dedications.contains("monumentality"));
}

#[test]
fn the_original_exodus_choice_still_values_a_founder_outside_bbg() {
    let mut g = Game::new_full(2, 32, 24, 716957, 250, 0, false);
    assert!(!g.base_ruleset.uses_bbg());
    g.world_era = 1;
    g.players[0].age = "golden".into();
    g.players[0].dedication_choices = 1;
    g.players[0].religion = Some("buddhism".into());
    play(&mut g);
    assert!(g.players[0].dedications.contains(EXODUS));
}

#[test]
fn a_peaceful_heroic_age_skips_drums_with_no_production_gain() {
    let mut g = founder();
    g.world_era = 2;
    g.players[0].age = "heroic".into();
    g.players[0].dedication_choices = 3;
    play(&mut g);
    assert_eq!(g.players[0].dedications.len(), 3);
    assert!(!g.players[0].dedications.contains(EXODUS));
}

#[test]
fn in_a_dark_age_great_people_still_pay_for_drums() {
    let mut g = founder();
    g.players[0].age = "dark".into();
    g.players[0]
        .last_era_triggers
        .insert("great_person".into(), 2);
    play(&mut g);
    assert!(g.players[0].dedications.contains(EXODUS));
}

#[test]
fn only_a_visible_wartime_attack_on_a_town_increases_the_production_weight() {
    let mut g = founder();
    let value = |g: &Game| drums_value(&g.player_decision_view(0), 0, 3.);
    let mut neutral = g.clone();
    neutral.spawn_unit("horseman", 1, (4, 10));
    assert_eq!(value(&neutral), 3.);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    let hidden = g.spawn_unit("horseman", 1, (14, 11));
    assert!(!g.player_decision_view(0).units.contains_key(&hidden));
    assert_eq!(value(&g), 3.);
    g.spawn_unit("settler", 1, (4, 9));
    assert_eq!(value(&g), 3.);
    g.spawn_unit("horseman", 1, (4, 10));
    assert!(value(&g) > 3.);
    assert_eq!(drums_value(&g.player_decision_view(0), 0, 0.), 0.);
}

#[test]
fn a_tie_after_first_suzerainty_is_no_second_world_first() {
    use civvis::game::{DuelTrades, GameOptions};
    use civvis::setup::{BaseRuleset, TurnStructure};
    let mut g = Game::new_with(GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        turn_structure: TurnStructure::Simultaneous,
        barbarians: false,
        seat_cheat_levels: (0..2).map(|pid| (pid, 0)).collect(),
        speed: "online".into(),
        ..GameOptions::new(2, 42, 28, 716959, 250, 2)
    });
    g.duel_trades = Some(DuelTrades::CplFfa);
    let (minor, free) = (2, 3);
    let envoy = Action::SendEnvoy { player: minor };
    g.turn = 42;
    g.world_era = 1;
    for pid in [1, 0] {
        g.players[pid].met.extend([1 - pid, minor]);
        g.players[minor].met.insert(pid);
        g.players[pid].envoys.clear();
        g.players[pid].envoys_free = 4;
        g.current = pid;
        g.board_written();
        for _ in 0..3 {
            g.apply(pid, &envoy).unwrap();
        }
        assert_eq!(g.envoys_at(pid, minor), 3);
        if pid == 1 {
            assert_eq!(g.suzerain_of(minor), Some(1));
        }
    }
    g.players[0].met.insert(free);
    g.players[free].met.insert(0);
    g.players[0].envoys_free += 2;
    for _ in 0..2 {
        g.apply(0, &Action::SendEnvoy { player: free }).unwrap();
    }
    assert_eq!(g.players[0].envoys_free, 1);
    g.players[0].age = "dark".into();
    g.players[0].normal_age_threshold = 12;
    g.players[0].golden_age_threshold = 20;
    g.players[0].era_score = 19;
    g.world_era_countdown_end = Some(43);
    g.board_written();
    let view = g.player_decision_view(0);
    assert_eq!(view.suzerain_of(minor), None);
    assert_eq!(view.envoys_at(1, minor), 3);
    // Breaking the tie is legal and wins the city-state, but the
    // rival already earned the two points for becoming its first Suzerain.
    let mut contest = g.clone();
    contest.apply(0, &envoy).unwrap();
    assert_eq!(contest.suzerain_of(minor), Some(0));
    assert_eq!(contest.players[0].era_score, 19);
    let orders = window(&view, 0);
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].action, Action::SendEnvoy { player: free });
    g.apply(0, &orders[0].action).unwrap();
    assert!(g.players[0].era_score >= g.players[0].golden_age_threshold);
}
