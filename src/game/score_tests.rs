//! Gathering Storm score formula, per the Civilopedia Score/Time rules:
//! 3/civic, 5/city, 2/district that takes a population slot (4 unique),
//! 1/building with wonders among them, 1/Citizen,
//! 5/Great Person, 10 founding a religion + 2 per foreign follower city,
//! 2/technology, 15/wonder, plus Era Score.
use super::{Action, Game};

fn one_city_game() -> (Game, u32) {
    let mut game = Game::new_full(2, 30, 18, 909, 200, 0, false);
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
    let city = game.player_city_ids(0)[0];
    (game, city)
}

#[test]
fn score_uses_the_gathering_storm_category_values() {
    let (mut game, city) = one_city_game();
    game.players[0].techs.clear();
    game.players[0].civics.clear();
    game.players[0].great_people.clear();
    game.players[0].religion = None;
    game.players[0].era_score = 0;
    let c = game.cities.get_mut(&city).unwrap();
    c.pop = 4;
    c.buildings = vec![crate::name!("palace"), crate::name!("monument")];
    c.districts.clear();
    c.wonders.clear();
    // 5 city + 4 Citizens + 2 buildings = 11
    let base = game.score(0);
    assert_eq!(base, 11);

    game.players[0].techs.insert(crate::name!("mining"));
    assert_eq!(game.score(0) - base, 2, "2 points per technology");
    game.players[0].civics.insert(crate::name!("code_of_laws"));
    assert_eq!(game.score(0) - base, 5, "3 points per civic");
    game.players[0].great_people.push("hypatia".to_string());
    assert_eq!(game.score(0) - base, 10, "5 points per Great Person");
    game.players[0].era_score = 7;
    assert_eq!(game.score(0) - base, 17, "Era Score adds its points");
}

#[test]
fn a_wonder_scores_fifteen_and_counts_as_a_building_too() {
    let (mut game, city) = one_city_game();
    let before = game.score(0);
    let pos = game.cities[&city].pos;
    let city = game.cities.get_mut(&city).unwrap();
    city.wonders.insert(crate::name!("pyramids"), pos);
    assert_eq!(game.score(0) - before, 16);
}

#[test]
fn a_district_scores_by_the_population_slot_it_takes() {
    let (mut game, city) = one_city_game();
    game.cities.get_mut(&city).unwrap().districts.clear();
    let before = game.score(0);
    let pos = game.cities[&city].pos;
    for (district, points) in [
        ("campus", 2),
        ("aerodrome", 2),
        ("government_plaza", 2),
        ("aqueduct", 0),
        ("dam", 0),
        ("canal", 0),
        ("spaceport", 0),
        ("neighborhood", 0),
        // Unique ones: 2 more where the district they replace takes a slot.
        ("royal_navy_dockyard", 4),
        ("street_carnival", 4),
        ("thanh", 2),
        ("bath", 0),
    ] {
        let mut game = game.clone();
        let city = game.cities.get_mut(&city).unwrap();
        city.districts.insert(crate::name::Name::new(district), pos);
        assert_eq!(game.score(0) - before, points, "{district}");
    }
}

#[test]
fn religion_scores_the_founding_bonus_and_foreign_followers() {
    let (mut game, _city) = one_city_game();
    let before = game.score(0);
    game.players[0].religion = Some("Home Faith".to_string());
    game.players[0].religion_beliefs = vec!["feed_the_world".into(), "tithe".into()];
    assert_eq!(game.score(0) - before, 10, "5 for each of two beliefs");

    let rival = game.player_city_ids(1)[0];
    game.cities
        .get_mut(&rival)
        .unwrap()
        .pressure
        .insert("Home Faith".to_string(), 500.0);
    assert_eq!(
        game.score(0) - before,
        12,
        "2 points per foreign city following our religion"
    );
}

/// Units score nothing in Civ 6 — the previous formula gave 1 point each,
/// which paid an AI for hoarding obsolete units at the turn limit.
#[test]
fn units_do_not_score() {
    let (mut game, city) = one_city_game();
    let before = game.score(0);
    let pos = game.cities[&city].pos;
    for _ in 0..5 {
        game.spawn_test_unit("warrior", 0, pos);
    }
    assert_eq!(game.score(0), before);
}

fn scored_capitals(base_ruleset: super::BaseRuleset) -> (Game, u32, u32) {
    let mut g = Game::new_with(super::GameOptions {
        base_ruleset,
        randomize_civs: true,
        civs: vec!["LEADER_TRAJAN".into(), "LEADER_CLEOPATRA".into()],
        barbarians: false,
        ..super::GameOptions::new(2, 36, 24, 59011, 250, 0)
    });
    let [home, away] = [0, 1].map(|pid| {
        let uid = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&uid].pos, None)
    });
    (g, home, away)
}

#[test]
fn league_score_keeps_each_line_in_tiebreak_order() {
    use super::BaseRuleset::*;
    for rules in [Civ6, Bbg, CplPractice] {
        let (mut g, home, away) = scored_capitals(rules);
        let city = g.cities.get_mut(&home).unwrap();
        city.pop = 4;
        city.buildings = vec![crate::name!("palace"), crate::name!("monument")];
        city.wonders.insert(crate::name!("pyramids"), city.pos);
        city.districts.clear();
        city.districts.insert(crate::name!("campus"), city.pos);
        let p = &mut g.players[0];
        p.era_score = 9;
        p.civics.clear();
        p.techs.clear();
        p.civics.insert(crate::name!("future_civic"));
        p.techs.insert(crate::name!("future_tech"));
        p.counters.insert("tree_completions:future_civic".into(), 2);
        p.counters.insert("tree_completions:future_tech".into(), 3);
        p.great_people = vec!["hypatia".into()];
        p.religion = Some("Home Faith".into());
        p.religion_beliefs = vec!["feed_the_world".into(), "tithe".into()];
        g.cities
            .get_mut(&away)
            .unwrap()
            .pressure
            .insert("Home Faith".into(), 500.0);
        let lines = if rules == Civ6 {
            [3, 2, 9, 6, 5, 2, 4, 5, 10, 6, 15]
        } else {
            [3, 1, 0, 8, 2, 2, 8, 3, 10, 9, 4]
        };
        assert_eq!(g.score_rank_key(0), (lines.iter().sum(), lines));
        assert_eq!(g.players[0].era_score, 9);
        assert_eq!(g.score_parts(0)[5], 10 + lines[1]);
        assert_eq!(g.score_parts(0)[2], 5);
    }
}

#[test]
fn a_league_opponent_sees_the_total_without_the_underlying_discoveries() {
    let (mut g, _, _) = scored_capitals(super::BaseRuleset::CplPractice);
    g.record_contact(0, 1);
    g.players[1].techs.clear();
    let before = g.score(1);
    g.players[1].techs.insert(crate::name!("mining"));
    g.players[1].era_score += 17;
    let view = g.player_decision_view(0);
    assert!(view.players[1].techs.is_empty());
    assert_eq!(view.score(1), before + 3);
    assert_eq!(view.score(1), g.score(1));
    std::sync::Arc::make_mut(&mut g.observed_score).insert(1, 123);
    assert_eq!(g.score(1), 123);
}

#[test]
fn the_turn_limit_uses_the_same_rules_as_the_public_scores() {
    use super::BaseRuleset::*;
    for rules in [Civ6, Bbg, CplPractice] {
        let (mut g, home, _) = scored_capitals(rules);
        g.cities.get_mut(&home).unwrap().pop = 20;
        g.players[1].era_score = 100;
        let winner = if rules == Civ6 { 1 } else { 0 };
        assert!(g.score(winner) > g.score(1 - winner));
        // Stay in the same era through the wrap. An era transition normally
        // spends both players' Era Score before the victory check.
        g.max_turns = 3;
        g.turn = g.max_turns;
        g.current = 1;
        g.do_end_turn();
        assert!(g.players[1].era_score >= 100);
        assert_eq!(g.victory_type.as_deref(), Some("score"));
        assert_eq!(g.winner, Some(winner));
    }
}
