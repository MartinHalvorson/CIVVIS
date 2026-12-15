use super::*;
use crate::{game::HostResearchQuote, name};
use std::sync::Arc;

fn persia() -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(2, 40, 24, 936012, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.players[0].civ = "Persia".into();
    g.found_city_for(0, (6, 12), None);
    g.found_city_for(0, (12, 12), None);
    g.found_city_for(1, (25, 12), None);
    g.at_war.insert((0, 1));
    for _ in 0..5 {
        g.spawn_test_unit("warrior", 0, (6, 12));
    }
    g.turn = 34;
    g.players[0].techs.extend(
        [
            "mining",
            "animal_husbandry",
            "archery",
            "pottery",
            "irrigation",
            "bronze_working",
            "masonry",
        ]
        .map(Name::new),
    );
    g.players[0].boosted_techs.insert(name!("writing"));
    Arc::make_mut(&mut g.host_research_quotes).insert(
        0,
        BTreeMap::from([
            (
                name!("writing"),
                HostResearchQuote {
                    cost: Some(20.0),
                    progress: Some(9.0),
                },
            ),
            (
                name!("iron_working"),
                HostResearchQuote {
                    cost: Some(60.0),
                    progress: Some(0.0),
                },
            ),
        ]),
    );
    let correction = 6.65 - AdvancedAi::seat_science_per_turn(&g, 0);
    Arc::make_mut(&mut g.observed_yield_adjustments)
        .entry(0)
        .or_default()
        .science = correction;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_campus_unlock_every_lane();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 10,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan)
}

fn pick(ai: &AdvancedAi, g: &Game, plan: &StrategicPlan) -> String {
    let mut board = g.clone();
    ai.advanced_research(&mut board, 0, plan);
    board.players[0].research.clone().unwrap()
}

#[test]
fn finish_writing_then_resume_the_upgrade() {
    let (mut g, mut ai, plan) = persia();
    assert_eq!(
        ai.wartime_modernization_tech(&g, 0),
        Some(name!("iron_working"))
    );
    assert_eq!(pick(&ai, &g, &plan), "writing");
    ai.disable_campus_unlock_every_lane();
    assert_eq!(pick(&ai, &g, &plan), "iron_working");
    ai.enable_campus_unlock_every_lane();
    g.players[0].techs.insert(name!("writing"));
    assert_eq!(pick(&ai, &g, &plan), "iron_working");
}

#[test]
fn keep_the_upgrade_for_supply_and_before_the_reveal() {
    let (g, ai, plan) = persia();
    let mut early = g.clone();
    early.players[0].techs.remove(&name!("bronze_working"));
    assert_eq!(pick(&ai, &early, &plan), "bronze_working");
    let mut supplied = g.clone();
    supplied.players[0]
        .strategic_resources
        .insert(name!("iron"), 1.0);
    assert_eq!(pick(&ai, &supplied, &plan), "iron_working");
    let mut paid = g.clone();
    Arc::make_mut(&mut paid.observed_strategic_income_adjustments)
        .insert(0, BTreeMap::from([(name!("iron"), 1.0)]));
    assert_eq!(pick(&ai, &paid, &plan), "iron_working");
    let mut mine = g.clone();
    let pos = *mine.cities[&mine.player_city_ids(0)[0]]
        .owned_tiles
        .iter()
        .next()
        .unwrap();
    mine.map.tiles.get_mut(&pos).unwrap().resource = Some(name!("iron"));
    assert_eq!(pick(&ai, &mine, &plan), "iron_working");
}

#[test]
fn leave_a_machinery_path_and_current_or_unoffered_research_alone() {
    let (mut g, ai, plan) = persia();
    let mut held = g.clone();
    held.players[0].research = Some("iron_working".into());
    assert_eq!(pick(&ai, &held, &plan), "iron_working");
    let mut closed = g.clone();
    Arc::make_mut(&mut closed.host_research_eligibility)
        .insert(0, BTreeMap::from([(name!("writing"), false)]));
    assert_eq!(pick(&ai, &closed, &plan), "iron_working");
    let mut nearly = g.clone();
    Arc::make_mut(&mut nearly.host_research_quotes)
        .get_mut(&0)
        .unwrap()
        .get_mut(&name!("iron_working"))
        .unwrap()
        .progress = Some(40.0);
    assert_eq!(pick(&ai, &nearly, &plan), "iron_working");
    for _ in 0..10 {
        g.spawn_test_unit("archer", 0, (6, 12));
    }
    g.players[0]
        .techs
        .extend([name!("wheel"), name!("engineering")]);
    assert_eq!(
        ai.wartime_modernization_tech(&g, 0),
        Some(name!("machinery"))
    );
    assert_eq!(pick(&ai, &g, &plan), "iron_working");
}
