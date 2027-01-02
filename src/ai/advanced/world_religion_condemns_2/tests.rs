use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::{CongressEffect, CongressResolution, CongressSession};
use std::collections::BTreeMap;

fn make_board() -> Game {
    let mut g = Game::new_full(4, 36, 26, 374_602, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    for pid in 0..4 {
        let pos = match pid {
            0 => (5, 5),
            1 => (15, 5),
            2 => (25, 5),
            _ => (15, 18),
        };
        g.found_city_for(pid, pos, None);
    }
    for a in 0..4 {
        for b in (a + 1)..4 {
            g.players[a].met.insert(b);
            g.players[b].met.insert(a);
        }
    }
    g.victory_conditions.religious = true;
    g.players[1].religion = Some("Orthodoxy".into());
    g.players[2].religion = Some("Taoism".into());
    // Seat 1's Orthodoxy holds seats 0, 1, and 3 (3/4 majors = match point).
    for cid in g.player_city_ids(1).into_iter().chain(g.player_city_ids(3)) {
        g.cities
            .get_mut(&cid)
            .unwrap()
            .pressure
            .insert("Orthodoxy".into(), 600.0);
    }
    for cid in g.player_city_ids(0) {
        g.cities
            .get_mut(&cid)
            .unwrap()
            .pressure
            .insert("Orthodoxy".into(), 200.0);
    }
    for cid in g.player_city_ids(2) {
        g.cities
            .get_mut(&cid)
            .unwrap()
            .pressure
            .insert("Taoism".into(), 600.0);
    }
    g.current = 0;
    g
}

fn world_religion_res() -> CongressResolution {
    CongressResolution {
        id: "world_religion".into(),
        title: "World Religion".into(),
        choices: vec![
            "A:Orthodoxy".into(),
            "B:Orthodoxy".into(),
            "A:Taoism".into(),
            "B:Taoism".into(),
        ],
        ballots: BTreeMap::new(),
    }
}

#[test]
fn off_by_default_and_exact_noop() {
    opt_in_off_in_both_controllers("world-religion-condemns-the-faith-2", |ai| {
        ai.world_religion_condemns_the_faith_2
    });
    let g = make_board();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!ai.world_religion_condemns_the_faith_enabled());
    assert!(ai.leading_religious_threat_faith(&g, 0).is_none());
    let res = world_religion_res();
    assert!(ai
        .world_religion_v2_choice_score(&g, 0, &res, GrandStrategy::Science, "B", "Orthodoxy")
        .is_none());
}

#[test]
fn v2_targets_leading_rival_faith_and_spends_favor_on_science_lane() {
    let mut g = make_board();
    g.players[0].diplomatic_favor = 80.0;
    let res = world_religion_res();
    g.congress = Some(CongressSession {
        convened: g.turn,
        closes: g.turn + 2,
        resolutions: vec![res.clone()],
    });
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_world_religion_condemns_the_faith_2();
    assert!(ai.world_religion_condemns_the_faith_enabled());

    let choice = ai.congress_choice(&g, 0, &res, GrandStrategy::Science);
    assert_eq!(choice.as_deref(), Some("B:Orthodoxy"));

    // Even without `tournament_ballots`, v2 votes on `world_religion` in native
    // simulation and puts Favor-backed votes behind Option B against the 2/4 leader.
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    ai.advanced_diplomacy(&mut g, 0, &plan);
    let ballot = g.congress.as_ref().unwrap().resolutions[0]
        .ballots
        .get(&0)
        .cloned();
    let Some((cast, votes)) = ballot else {
        panic!("expected world_religion ballot to be cast");
    };
    assert_eq!(cast, "B:Orthodoxy");
    assert!(votes >= 3, "expected Favor-backed ballot, got {votes}");
}

#[test]
fn v2_keeps_option_a_on_religion_lane_for_own_faith() {
    let mut g = make_board();
    g.players[0].religion = Some("Buddhism".into());
    let mut res = world_religion_res();
    res.choices.push("A:Buddhism".into());
    res.choices.push("B:Buddhism".into());
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_world_religion_condemns_the_faith_2();
    let choice = ai.congress_choice(&g, 0, &res, GrandStrategy::Religion);
    assert_eq!(choice.as_deref(), Some("A:Buddhism"));
}

#[test]
fn v2_hunts_and_pursues_option_b_spreaders_at_peace_on_any_lane() {
    let mut g = make_board();
    g.active_congress_effects.push(CongressEffect {
        resolution: "world_religion".into(),
        outcome: "B".into(),
        target: "Orthodoxy".into(),
        expires: g.turn + 20,
    });
    let scout = g.spawn_test_unit("scout", 0, (6, 5));
    let apostle = g.spawn_test_unit("apostle", 1, (8, 5));
    g.units.get_mut(&apostle).unwrap().religion = Some("Orthodoxy".into());
    let favor_before = g.players[0].diplomatic_favor;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_world_religion_condemns_the_faith_2();
    let hunters = ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
    assert!(!g.is_at_war(0, 1), "must remain at peace");
    assert!(hunters.contains(&scout), "scout must hunt at peace");
    assert!(!g.units.contains_key(&apostle), "apostle must be condemned");
    assert_eq!(
        g.players[0].diplomatic_favor,
        favor_before + 25.0,
        "peaceful option B condemnation pays +25 Favor"
    );
}

/// Seat 0 of a table of three beside the person in seat `person`, told of it.
/// The seat in the middle plays for Religion.
fn at_the_table(g: &mut Game, person: usize) -> AdvancedAi {
    g.human_seats = [person].into();
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    ai.enable_world_religion_condemns_the_faith_2();
    crate::strategies::sit_at(&mut ai, "jack:me,holy,tourist").unwrap();
    ai.choose_early_victory(g, 0);
    ai
}

#[test]
fn a_table_condemns_the_persons_faith_and_not_its_own() {
    // Default independent seats condemn a threatening religion symmetrically;
    // explicit `table_has_one_faith` opts into cooperative team play.
    for (opt_in, person, condemned) in [
        (false, 3, true),
        (false, 1, true),
        (true, 3, false),
        (true, 1, true),
    ] {
        let mut g = make_board();
        g.players[2].religion = None;
        g.turn = 1;
        g.active_congress_effects.push(CongressEffect {
            resolution: "world_religion".into(),
            outcome: "B".into(),
            target: "Orthodoxy".into(),
            expires: g.turn + 20,
        });
        let mut ai = at_the_table(&mut g, person);
        if opt_in {
            ai.table_has_one_faith = true;
        }
        let threat = ai.leading_religious_threat_faith(&g, 0);
        assert_eq!(
            threat.is_some(),
            condemned,
            "{opt_in} the ballot, person {person}"
        );
        g.spawn_test_unit("scout", 0, (6, 5));
        let apostle = g.spawn_test_unit("apostle", 1, (8, 5));
        g.units.get_mut(&apostle).unwrap().religion = Some("Orthodoxy".into());
        ai.plan_heretic_hunt(&mut g, 0, &BTreeSet::new());
        assert_eq!(
            !g.units.contains_key(&apostle),
            condemned,
            "{opt_in} person {person}"
        );
    }
}
