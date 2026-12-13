use super::*;
use crate::name;
use std::sync::Arc;

fn capital() -> (Game, u32, Pos) {
    let mut g = Game::new(2, 24, 16, 936015, 250, 0);
    g.victory_conditions.diplomatic = false;
    g.victory_conditions.religious = false;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    g.players[0].techs.insert(name!("mining"));
    let cid = g.player_city_ids(0)[0];
    let city = &g.cities[&cid];
    let pos = *city.owned_tiles.iter().find(|p| **p != city.pos).unwrap();
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = name!("grassland");
    tile.hills = true;
    tile.feature = None;
    tile.resource = None;
    tile.improvement = None;
    Arc::make_mut(&mut g.observed_city_worked_tiles).insert(cid, vec![pos]);
    assert!(g
        .valid_builder_improvements(0, pos)
        .contains(&name!("mine")));
    (g, cid, pos)
}

fn governor(target: VictoryTarget) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    ai.enable_builders_improve_the_worked_for_production();
    ai
}

#[test]
fn both_openings_credit_the_mine_only_under_a_citizen() {
    let (mut g, cid, pos) = capital();
    for lane in [VictoryTarget::Science, VictoryTarget::Culture] {
        let ai = governor(lane);
        let score =
            |g: &Game| ai.worked_production_premium(g, 0, pos, "mine", GrandStrategy::Expansion);
        let enhanced = score(&g);
        g.victory_conditions.religious = true;
        let base = score(&g);
        assert!(base > 0.0);
        assert_eq!(enhanced, base + SCIENCE_ROAD_IMPROVEMENT_PREMIUM);
        g.victory_conditions.religious = false;
        g.victory_conditions.diplomatic = true;
        assert_eq!(score(&g), base);
        g.victory_conditions.diplomatic = false;
        Arc::make_mut(&mut g.observed_city_worked_tiles).insert(cid, vec![]);
        assert_eq!(score(&g), 0.0);
        Arc::make_mut(&mut g.observed_city_worked_tiles).insert(cid, vec![pos]);
    }
}

#[test]
fn an_earned_eureka_or_a_finished_technology_needs_no_more_mines() {
    let (mut g, _, pos) = capital();
    let ai = governor(VictoryTarget::Culture);
    let bonus = |g: &Game| ai.worked_mine_head_start(g, 0, pos, "mine");
    assert!(bonus(&g) > 0.0);
    assert_eq!(ai.worked_mine_head_start(&g, 0, pos, "farm"), 0.0);
    assert_eq!(
        governor(VictoryTarget::Domination).worked_mine_head_start(&g, 0, pos, "mine"),
        0.0
    );
    g.players[0].boosted_techs.insert(name!("apprenticeship"));
    assert_eq!(bonus(&g), 0.0);
    g.players[0].boosted_techs.clear();
    g.players[0].techs.insert(name!("apprenticeship"));
    assert_eq!(bonus(&g), 0.0);
}

#[test]
fn science_never_pays_twice_for_the_same_eureka() {
    let (mut g, cid, pos) = capital();
    let mut ai = governor(VictoryTarget::Science);
    ai.enable_science_road_builds_its_eurekas();
    let builder = g.spawn_unit("builder", 0, g.cities[&cid].pos);
    g.units.get_mut(&builder).unwrap().charges = 3;
    let site_value = |g: &Game| ai.worked_mine_head_start(g, 0, pos, "mine");
    let road_value = |g: &Game| ai.science_road_builder_premium(g, pos, "mine");
    assert_eq!(road_value(&g), 0.0);
    assert_eq!(site_value(&g), SCIENCE_ROAD_IMPROVEMENT_PREMIUM);
    g.players[0]
        .techs
        .extend([name!("currency"), name!("horseback_riding")]);
    assert_eq!(road_value(&g), SCIENCE_ROAD_IMPROVEMENT_PREMIUM);
    assert_eq!(site_value(&g), 0.0);
}
