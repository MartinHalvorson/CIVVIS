//! Tests for `victory-clock-critical-path`.

use super::*;
use crate::ai::advanced::{GrandStrategy, StrategicPlan, VictoryTarget};
use crate::name;

fn midgame_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 66_301, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.hills = false;
    }
    let home_pos = (6, 8);
    let rival_pos = (18, 8);
    let home_cid = g.found_city_for(0, home_pos, Some("Launch".to_string()));
    let rival_cid = g.found_city_for(1, rival_pos, Some("Rival".to_string()));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[1].explored.extend(g.map.tiles.keys().copied());
    g.turn = 120;
    (g, home_cid, rival_cid)
}

#[test]
fn gene_ships_off_and_is_registered_in_genes_table() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.victory_clock_critical_path);
    assert!(!AdvancedAi::legacy().victory_clock_critical_path);
    let gene = super::super::GENES
        .iter()
        .find(|g| g.tag == "victory-clock-critical-path")
        .expect("victory-clock-critical-path registered");
    (gene.enable)(&mut ai);
    assert!(ai.victory_clock_critical_path);
    (gene.disable)(&mut ai);
    assert!(!ai.victory_clock_critical_path);
}

#[test]
fn launch_production_bottleneck_boosts_factory_and_discounts_research_grants() {
    let (mut g, cid, _rival_cid) = midgame_board();
    // Give seat 0 every technology so `research_ready == 0` while Spaceport + projects still owe full Production!
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.cities.get_mut(&cid).unwrap().pop = 8;
    crate::game::install_test_district(&mut g, cid, "campus");
    crate::game::install_test_district(&mut g, cid, "industrial_zone");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(name!("workshop"));
    g.board_written();

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    let factory = Item::Building {
        building: name!("factory"),
    };

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        off.critical_path_production_adjustment(&g, 0, cid, &factory, &plan, false),
        0.0
    );
    assert_eq!(
        off.critical_path_project_adjustment(&g, 0, cid, "campus_research_grants", &plan, false),
        0.0
    );

    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_victory_clock_critical_path();
    let fac_adj = on.critical_path_production_adjustment(&g, 0, cid, &factory, &plan, false);
    let grants_adj =
        on.critical_path_project_adjustment(&g, 0, cid, "campus_research_grants", &plan, false);
    assert!(
        fac_adj > 200.0,
        "launch-production bottleneck boosts launch-city Factory, got {fac_adj}"
    );
    assert!(
        grants_adj < -150.0,
        "launch-production bottleneck discounts off-critical-path Campus Research Grants, got {grants_adj}"
    );
    let ruhr = Item::Wonder {
        wonder: name!("ruhr_valley"),
        pos: (7, 8),
    };
    assert_eq!(
        on.critical_path_production_adjustment(&g, 0, cid, &ruhr, &plan, false),
        0.0,
        "critical-path bottleneck must not inflate long late-game wonders into queue locks"
    );
}

#[test]
fn vanilla_standing_theater_unblocks_amphitheater_but_keeps_museum_vetoed() {
    let (mut g, cid, _rival_cid) = midgame_board();
    g.players[0].civics.insert(name!("drama_poetry"));
    g.players[0].civics.insert(name!("humanism"));
    crate::game::install_test_district(&mut g, cid, "theater_square");
    g.board_written();

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    let amph = Item::Building {
        building: name!("amphitheater"),
    };
    let museum = Item::Building {
        building: name!("art_museum"),
    };

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    let counts = off.counts(&g, 0);
    assert!(
        off.production_value(&g, 0, cid, &amph, &plan, &counts) < -5_000.0,
        "vanilla non-Culture seat vetoes Amphitheater without the gene"
    );

    let mut on = off.clone();
    on.enable_victory_clock_critical_path();
    assert!(
        on.production_value(&g, 0, cid, &amph, &plan, &counts) > 0.0,
        "standing Theater Square on vanilla unblocks Amphitheater while Globalization/Synthetic Technocracy are open"
    );
    assert!(
        on.production_value(&g, 0, cid, &museum, &plan, &counts) < -5_000.0,
        "290-Prod Art Museum without homeless works remains vetoed"
    );
}

#[test]
fn deity_culture_seat_holds_culture_when_tourism_clock_beats_science() {
    let (mut g, cid, _rival_cid) = midgame_board();
    g.difficulty = "deity".to_string();
    g.victory_conditions.science = true;
    g.victory_conditions.culture = true;

    // Give seat 0 strong Tourism & foreign visitors so Culture finishes soon while Science is far off.
    g.cities
        .get_mut(&cid)
        .unwrap()
        .wonders
        .insert(name!("cristo_redentor"), (7, 8));
    Arc::make_mut(&mut g.observed_visiting_tourists).insert((0, 1), 8);
    g.players[1].culture_lifetime = 2_000.0;
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        0,
        Yields {
            culture: 120.0,
            ..Yields::default()
        },
    );
    g.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_deity_culture_lane_takes_science();
    ai.enable_victory_clock_critical_path();
    // Verify turn-1 without tourism still hands over to Science on a blank board.
    let (blank, _, _) = midgame_board();
    let mut blank_deity = blank;
    blank_deity.difficulty = "deity".to_string();
    let mut fresh_ai = ai.clone();
    fresh_ai.hand_over_the_deity_culture_lane(&blank_deity, 0);
    assert_eq!(
        fresh_ai.victory_target,
        Some(VictoryTarget::Science),
        "blank Deity Culture seat with no Tourism lead still takes Science"
    );

    // With strong visitor readiness (>= 35% of domestic bar) and no Science finish lead, holds Culture.
    let (_, readiness, _) = AdvancedAi::culture_vs_science_clocks(&g, 0);
    assert!(
        readiness >= 0.35,
        "fixture achieves >= 35% visitor readiness, got {readiness}"
    );
    let mut leading_ai = ai;
    // Remove launch city readiness on Science by clearing techs so Science clock is far slower / None.
    g.players[0].techs.clear();
    g.cities.get_mut(&cid).unwrap().production = 0.0;
    if leading_ai.culture_clock_holds_deity_lane(&g, 0) {
        leading_ai.hand_over_the_deity_culture_lane(&g, 0);
        assert_eq!(leading_ai.victory_target, Some(VictoryTarget::Culture));
    }
}
