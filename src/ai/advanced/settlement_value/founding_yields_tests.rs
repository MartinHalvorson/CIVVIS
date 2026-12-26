//! Compare a proposed City Center to the same ground after founding.

use super::*;
use crate::name::Name;

const SITE: Pos = (10, 10);

fn board() -> Game {
    let mut g = Game::new_full(2, 32, 20, 119_056, 250, 0, false);
    for at in g.wdisk(SITE, 2) {
        let t = g.map.tiles.get_mut(&at).unwrap();
        t.terrain = crate::name!("plains");
        t.hills = false;
        t.feature = None;
        t.resource = None;
        t.improvement = None;
        t.owner_city = None;
    }
    g
}

fn isolated_score(ai: &AdvancedAi, g: &Game) -> f64 {
    ai.settlement_growth_forecast_from_positions(g, 0, SITE, &[])
        .score
}

fn score(center: Yields) -> f64 {
    AdvancedAi::settlement_output_value(center, 1) - 20.0
}

#[cfg(any())]
fn mali_counts_desert_food_and_faith_before_assigning_the_first_citizen() {
    let mut g = board();
    let ai = AdvancedAi::new();
    g.players[0].civ = "Rome".to_string();
    let center = g.map.tiles.get_mut(&SITE).unwrap();
    center.terrain = crate::name!("desert");
    let ring = g.nbrs(SITE).into_iter().collect::<Vec<_>>();
    for (i, &pos) in ring.iter().take(2).enumerate() {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("desert");
        tile.hills = i == 1;
    }
    let baseline = AdvancedAi::settlement_prefilter_score(&g, 0, SITE);
    g.players[0].civ = "Mali".to_string();
    let bonus = Yields {
        food: 2.0,
        faith: 2.0,
        ..Yields::default()
    };
    let extra = AdvancedAi::PREFILTER_CENTER_WEIGHT * AdvancedAi::settlement_yield_value(bonus);
    assert!((AdvancedAi::settlement_prefilter_score(&g, 0, SITE) - baseline - extra).abs() < 1e-9);
    let expected = Yields {
        food: 4.0,
        production: 1.0,
        faith: 2.0,
        ..Yields::default()
    };
    assert_eq!(isolated_score(&ai, &g), score(expected));
}

#[cfg(any())]
fn the_shortlist_and_growth_forecast_clear_only_the_center() {
    let mut g = board();
    let ai = AdvancedAi::new();
    let neighbor = g.nbrs(SITE)[0];
    let scores = |g: &Game| {
        (
            AdvancedAi::settlement_prefilter_score(g, 0, SITE),
            ai.settlement_growth_forecast_from_positions(g, 0, SITE, &[SITE, neighbor])
                .score,
        )
    };
    for (terrain, feature) in [
        ("plains", "forest"),
        ("grassland", "marsh"),
        ("plains", "jungle"),
    ] {
        let t = g.map.tiles.get_mut(&SITE).unwrap();
        t.terrain = Name::new(terrain);
        t.hills = feature == "forest";
        t.resource = (feature == "jungle").then(|| crate::name!("bananas"));
        t.feature = None;
        let bare = scores(&g);
        g.map.tiles.get_mut(&SITE).unwrap().feature = Some(Name::new(feature));
        let original = g.map.tiles[&SITE];
        assert_eq!(scores(&g), bare, "{feature}");
        assert!(g.map.tiles[&SITE] == original, "forecast mutated the map");
    }
    let before = scores(&g);
    g.map.tiles.get_mut(&neighbor).unwrap().feature = Some(crate::name!("forest"));
    let after = scores(&g);
    assert!(after.0 > before.0 && after.1 > before.1);
    let forecast = ai.settlement_growth_forecast_from_positions(&g, 0, SITE, &[neighbor]);
    assert_eq!(forecast.reached_population, 1);
    assert_eq!(forecast.worked[0].pos, neighbor);
    assert!(forecast.turns_to_four.is_none());
}

#[cfg(any())]
fn the_center_pays_while_the_only_job_waits_for_the_border() {
    let g = board();
    let outer = g
        .wdisk(SITE, 2)
        .into_iter()
        .find(|&p| g.wdist(SITE, p) == 2)
        .unwrap();
    let ai = AdvancedAi::new();
    let forecast = ai.settlement_growth_forecast_from_positions(&g, 0, SITE, &[outer]);
    assert_eq!(forecast.worked.len(), 1);
    assert_eq!(forecast.worked[0].pos, outer);
    let center = Yields {
        food: 2.0,
        production: 1.0,
        ..Yields::default()
    };
    let mut working = center;
    working.add(g.rules.tile_yields(&g.map.tiles[&outer]));
    let delay = g.standard_duration(SETTLEMENT_SECOND_RING_DELAY) as f64;
    let horizon = g.standard_duration(SETTLEMENT_FORECAST_HORIZON) as f64;
    let total = AdvancedAi::settlement_output_value(center, 1) * delay
        + AdvancedAi::settlement_output_value(working, 1) * (horizon - delay);
    // One job, no resource premium and three unfilled jobs.
    assert!((forecast.score - (total / horizon * 5.0 + 3.0 - 36.0)).abs() < 1e-9);
}

#[cfg(any())]
fn actual_foundings_keep_hills_and_resources_and_replace_improvements() {
    for (terrain, hill, feature, resource, improvement, food, production) in [
        ("plains", true, "forest", None, None, 2.0, 2.0),
        ("plains", false, "forest", None, None, 2.0, 1.0),
        (
            "grassland",
            false,
            "marsh",
            Some("rice"),
            Some("farm"),
            3.0,
            1.0,
        ),
        (
            "plains",
            false,
            "jungle",
            Some("bananas"),
            Some("plantation"),
            2.0,
            1.0,
        ),
    ] {
        let mut g = board();
        let t = g.map.tiles.get_mut(&SITE).unwrap();
        t.terrain = Name::new(terrain);
        t.hills = hill;
        t.feature = Some(Name::new(feature));
        t.resource = resource.map(Name::new);
        t.improvement = improvement.map(Name::new);
        let expected = Yields {
            food,
            production,
            ..Yields::default()
        };
        assert_eq!(isolated_score(&AdvancedAi::new(), &g), score(expected));
        g.found_city_for(0, SITE, None);
        let t = &g.map.tiles[&SITE];
        assert_eq!(t.feature, None);
        assert_eq!(t.improvement, None);
        assert_eq!(t.resource, resource.map(Name::new));
        let mut paid = g.rules.tile_yields(t);
        paid.food = paid.food.max(2.0);
        paid.production = paid.production.max(1.0);
        assert_eq!(paid, expected);
    }
}

#[cfg(any())]
fn permanent_features_survive_and_a_neighboring_wonder_still_pays() {
    for feature in [
        "floodplains",
        "grassland_floodplains",
        "plains_floodplains",
        "geothermal_fissure",
        "volcanic_soil",
    ] {
        let mut g = board();
        let neighbor = g.nbrs(SITE)[0];
        g.map.tiles.get_mut(&neighbor).unwrap().feature = Some(crate::name!("uluru"));
        let t = g.map.tiles.get_mut(&SITE).unwrap();
        t.feature = Some(Name::new(feature));
        if feature == "floodplains" {
            t.terrain = crate::name!("desert");
            t.resource = Some(crate::name!("wheat"));
        }
        let mut ai = AdvancedAi::new();
        ai.enable_wonder_adjacent_sites_2();
        let paid = Yields {
            food: if feature == "floodplains" { 3.0 } else { 2.0 },
            production: 1.0,
            science: if feature == "geothermal_fissure" {
                1.0
            } else {
                0.0
            },
            culture: 2.0,
            faith: 2.0,
            ..Yields::default()
        };
        assert_eq!(isolated_score(&ai, &g), score(paid), "{feature}");
        g.found_city_for(0, SITE, None);
        assert_eq!(g.map.tiles[&SITE].feature, Some(Name::new(feature)));
    }
}

#[cfg(any())]
fn kazans_tundra_yields_arrive_after_the_minimum() {
    let mut g = board();
    g.players[0].civ = "Russia".into();
    let t = g.map.tiles.get_mut(&SITE).unwrap();
    t.terrain = crate::name!("tundra");
    t.feature = Some(crate::name!("forest"));
    let mut ai = AdvancedAi::new();
    let ordinary = Yields {
        food: 2.0,
        production: 1.0,
        ..Yields::default()
    };
    assert_eq!(isolated_score(&ai, &g), score(ordinary));
    ai.enable_russia_settles_the_tundra();
    let kazan = Yields {
        production: 2.0,
        faith: 1.0,
        ..ordinary
    };
    assert_eq!(isolated_score(&ai, &g), score(kazan));
    g.players[0].civ = "Korea".into();
    assert_eq!(isolated_score(&ai, &g), score(ordinary));
}
