use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::install_test_district;
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

fn settler() -> Item {
    AdvancedAi::early_settler_item()
}

fn quote(g: &mut Game, cid: u32, item: &Item, turns: f64, cost: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(item),
            crate::game::HostMenuEntry {
                cost: Some(cost),
                turns: Some(turns),
            },
        );
}

/// An Online t35 board with three cities and no Campus: the capital trains the
/// floor's Settler with 20 Production paid and is quoted a five-turn Campus;
/// the other two are at one citizen. Every site is flat grassland hills.
fn board(target: VictoryTarget) -> (Game, AdvancedAi, u32, StrategicPlan, Item) {
    let mut g = Game::new_full(2, 36, 20, 95_344, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
    }
    g.players[0].civ = "Gran Colombia".to_string();
    for tech in ["pottery", "writing", "mining", "masonry", "bronze_working"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let ids: Vec<_> = [(5, 5), (15, 5), (25, 5)]
        .into_iter()
        .map(|pos| g.found_city_for(0, pos, None))
        .collect();
    g.game_speed = GameSpeed::Online;
    g.turn = 35;
    for &id in &ids {
        let city = g.cities.get_mut(&id).unwrap();
        city.pop = 1;
        city.production = 0.0;
        city.queue = vec![Item::Building {
            building: crate::name!("walls"),
        }];
        let production = g.city_yields(id).production;
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            id,
            Yields {
                production: 11.0 - production,
                ..Default::default()
            },
        );
    }
    let cid = ids[0];
    let capital = g.cities.get_mut(&cid).unwrap();
    capital.pop = 5;
    capital.queue = vec![settler()];
    capital.production = 20.0;
    let campus = BasicAi::first_campus_item(&g, 0, cid).unwrap();
    quote(&mut g, cid, &campus, 5.0, 56.0);
    quote(&mut g, cid, &settler(), 8.0, 85.0);
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_early_settler_floor();
    ai.enable_every_lane_claims_its_first_campus();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 9,
        assessed_turn: g.turn,
    };
    assert!(ai.early_settler_floor_holds(&g, 0, cid, &plan));
    assert!(!AdvancedAi::empire_has_a_campus(&g, 0));
    (g, ai, cid, plan, campus)
}

#[test]
fn ships_off() {
    opt_in_off_in_both_controllers("every-lane-claims-its-first-campus", |ai| {
        ai.every_lane_claims_its_first_campus
    });
}

#[test]
fn a_culture_seats_first_campus_goes_ahead_of_the_floor_settler() {
    let (mut g, mut ai, cid, plan, campus) = board(VictoryTarget::Culture);
    let mut off = ai.clone();
    off.disable_every_lane_claims_its_first_campus();
    let mut control = g.clone();
    off.claim_free_slot_campus(&mut control, 0, &plan);
    assert_eq!(control.cities[&cid].queue.first(), Some(&settler()));

    let journal = crate::reasoning::Journal::recording();
    journal.begin_turn(g.turn, 0);
    ai.attach_journal(journal.handle());
    ai.claim_free_slot_campus(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue.first(), Some(&campus));
    assert_eq!(g.item_invested_production(cid, &settler()), 20.0);
    let thoughts = journal.since(0).thoughts;
    assert!(
        thoughts.iter().any(|thought| thought
            .detail
            .starts_with("every-lane-claims-its-first-campus:")),
        "{thoughts:?}"
    );
    // The committed Campus keeps its queue against the floor.
    g.cities.get_mut(&cid).unwrap().production = 0.0;
    ai.claim_early_settler_floor(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue.first(), Some(&campus));
}

/// The Science, Domination and Score seats keep their own genes, and a
/// Religion seat waits for its religion or for the race to close.
#[test]
fn each_lane_takes_it_on_its_own_terms() {
    for (target, religion, takes) in [
        (VictoryTarget::Culture, false, true),
        (VictoryTarget::Diplomacy, false, true),
        (VictoryTarget::Religion, false, false),
        (VictoryTarget::Religion, true, true),
        (VictoryTarget::Science, false, false),
        (VictoryTarget::Domination, false, false),
        (VictoryTarget::Score, false, false),
    ] {
        let (mut g, ai, _, _, _) = board(target);
        if religion {
            g.players[0].religion = Some("Catholicism".into());
        }
        assert_eq!(
            ai.every_lane_opens_its_first_campus(&g, 0),
            takes,
            "{target:?}, religion {religion}"
        );
    }
    let (mut g, ai, _, _, _) = board(VictoryTarget::Religion);
    assert!(ai.prophet_race_open_for(&g, 0));
    g.turn = g.max_turns;
    assert!(!ai.prophet_race_open_for(&g, 0));
    assert!(ai.every_lane_opens_its_first_campus(&g, 0));
}

/// One Campus ends the rule, and a war or a second city still missing keeps
/// it shut.
#[test]
fn it_ends_with_the_first_campus_and_stands_aside_in_a_war() {
    let (mut g, ai, cid, plan, _) = board(VictoryTarget::Culture);
    let mut war = g.clone();
    war.at_war.insert((0, 1));
    ai.claim_free_slot_campus(&mut war, 0, &plan);
    assert_eq!(war.cities[&cid].queue.first(), Some(&settler()));

    let other = g
        .player_city_ids(0)
        .into_iter()
        .find(|id| *id != cid)
        .unwrap();
    install_test_district(&mut g, other, "campus");
    assert!(!ai.every_lane_opens_its_first_campus(&g, 0));
    ai.claim_free_slot_campus(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue.first(), Some(&settler()));
}
