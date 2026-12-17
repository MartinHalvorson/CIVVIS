use super::*;
use crate::game::Action;

fn board() -> Game {
    let mut g = Game::new_full(2, 32, 24, 91_435_680, 250, 0, false);
    g.players[0].civ = "America".to_string();
    for _ in 0..2 {
        let pos = g
            .map
            .tiles
            .values()
            .find(|tile| {
                g.rules.is_passable(tile)
                    && !g.rules.is_water(tile)
                    && tile.district.is_none()
                    && tile.owner_city.is_none()
                    && g.cities
                        .values()
                        .all(|city| g.wdist(city.pos, tile.pos) >= 5)
            })
            .unwrap()
            .pos;
        g.found_city_for(0, pos, None);
    }
    for cid in g.player_city_ids(0) {
        let housing = g.city_housing(&g.cities[&cid]);
        g.cities.get_mut(&cid).unwrap().pop = housing.ceil() as i32;
    }
    g.players[0].techs.clear();
    g
}

fn ai() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai
}

fn deny_district_space(g: &mut Game) {
    for cid in g.player_city_ids(0) {
        let city = g.cities[&cid].clone();
        for pos in city.owned_tiles {
            if pos != city.pos {
                g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
            }
        }
    }
}

#[test]
fn boosts_and_overflow_match_the_engine_without_double_counting_active_progress() {
    for civ in ["America", "China"] {
        let mut g = board();
        g.players[0].civ = civ.to_string();
        let tech = crate::name!("pottery");
        let path = [tech].into_iter().collect();
        g.players[0].boosted_techs.insert(tech);
        g.players[0].research_overflow = 3.0;
        let before = AdvancedAi::housing_research_path_cost(&g, 0, &path);
        g.apply(0, &Action::Research { tech }).unwrap();
        let expected = g.tech_cost(tech.as_str()) - g.players[0].research_progress;
        assert!(
            (before - expected).abs() < 1e-9,
            "{civ}: {before} vs {expected}"
        );
        assert_eq!(
            AdvancedAi::housing_research_path_cost(&g, 0, &path),
            expected
        );
        g.players[0].research_progress += 2.0;
        assert_eq!(
            AdvancedAi::housing_research_path_cost(&g, 0, &path),
            expected - 2.0
        );
    }
}

#[test]
fn the_rewrite_changes_the_actual_research_order() {
    let mut original = board();
    let mut rewritten = original.clone();
    let plan = super::super::StrategicPlan {
        strategy: super::super::GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: original.turn,
        rush: false,
    };
    let mut controller = AdvancedAi::legacy();
    controller.enable_housing_research();
    controller.advanced_research(&mut original, 0, &plan);
    controller.advanced_research(&mut rewritten, 0, &plan);
    assert_eq!(rewritten.players[0].research.as_deref(), Some("pottery"));
    assert_ne!(original.players[0].research, rewritten.players[0].research);
}
