//! `builders-improve-the-worked-for-production`: a Mine under a citizen
//! gains on a Farm on an idle flat; a starving city pays no premium; off,
//! every value is the stock one.

use super::*;
use std::sync::Arc;

/// A founded capital with Mining and Irrigation, one owned hill a Mine can
/// work and one owned flat a Farm can, both of `terrain`.
fn capital_with_a_hill_and_a_flat(terrain: &str) -> (Game, u32, Pos, Pos) {
    let mut game = Game::new(2, 24, 16, 936015, 200, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    game.players[0]
        .techs
        .extend([crate::name!("mining"), crate::name!("irrigation")]);
    let mut owned = game.cities[&capital]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != home);
    let hill = owned.next().expect("the capital owns a workable plot");
    let flat = owned.next().expect("the capital owns a second plot");
    for (pos, hills) in [(hill, true), (flat, false)] {
        let tile = game.map.tiles.get_mut(&pos).expect("work plot");
        tile.terrain = Name::new(terrain);
        tile.feature = None;
        tile.hills = hills;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    assert!(
        game.valid_improvements(0, hill)
            .contains(&crate::name!("mine")),
        "fixture: a Mine is legal on the hill"
    );
    assert!(
        game.valid_improvements(0, flat)
            .contains(&crate::name!("farm")),
        "fixture: a Farm is legal on the flat"
    );
    (game, capital, hill, flat)
}

/// The capital works exactly `tiles`, as a live mirror reports it.
fn works(game: &mut Game, capital: u32, tiles: &[Pos]) {
    Arc::make_mut(&mut game.observed_city_worked_tiles).insert(capital, tiles.to_vec());
}

/// The Builder's score for `improvement` on `pos`: the value every routing
/// site maximises, foundation bonus included.
fn builder_value(
    game: &Game,
    ai: &AdvancedAi,
    capital: u32,
    pos: Pos,
    improvement: &str,
    strategy: GrandStrategy,
) -> f64 {
    let shortfall = ai.city_production_foundation_shortfall(game, 0, capital);
    ai.production_foundation_improvement_value(game, 0, pos, improvement, strategy, shortfall)
}

fn governor(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    if gene {
        ai.enable_builders_improve_the_worked_for_production();
    }
    ai
}

#[test]
fn a_malian_mine_first_earns_a_production_premium_at_apprenticeship() {
    let (mut g, cid, hill, _) = capital_with_a_hill_and_a_flat("grassland");
    g.players[0].civ = "Mali".to_string();
    g.cities.get_mut(&cid).unwrap().pop = 1;
    works(&mut g, cid, &[hill]);
    let ai = governor(true);
    let premium =
        |g: &Game| ai.worked_production_premium(g, 0, hill, "mine", GrandStrategy::Science);
    let change = AdvancedAi::improvement_tree_yields(&g, 0, "mine");
    assert_eq!((change.production, change.gold), (-1.0, 4.0));
    assert_eq!(premium(&g), 0.0);
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    assert!(premium(&g) > 0.0);
    g.players[0].civ = "Gaul".to_string();
    let gaul = AdvancedAi::improvement_tree_yields(&g, 0, "mine");
    assert_eq!((gaul.production, gaul.culture, gaul.gold), (1.0, 1.0, 0.0));
}

#[test]
fn builders_improve_the_worked_for_production_is_off_by_default_and_reversible() {
    let (mut game, capital, hill, flat) = capital_with_a_hill_and_a_flat("grassland");
    works(&mut game, capital, &[hill]);
    assert!(!AdvancedAi::new().builders_improve_the_worked_for_production);
    assert!(!AdvancedAi::legacy().builders_improve_the_worked_for_production);
    let stock = governor(false);
    let strategy = GrandStrategy::Conquest;
    assert_eq!(
        stock.worked_production_premium(&game, 0, hill, "mine", strategy),
        0.0
    );
    let mut ai = governor(false);
    ai.enable_builders_improve_the_worked_for_production();
    assert!(ai.worked_production_premium(&game, 0, hill, "mine", strategy) > 0.0);
    ai.disable_builders_improve_the_worked_for_production();
    for (pos, improvement) in [(hill, "mine"), (flat, "farm")] {
        assert_eq!(
            builder_value(&game, &ai, capital, pos, improvement, strategy),
            builder_value(&game, &stock, capital, pos, improvement, strategy),
            "off: the stock value of a {improvement}"
        );
        assert_eq!(
            ai.worthwhile_improvements(&game, 0, pos, strategy),
            stock.worthwhile_improvements(&game, 0, pos, strategy),
            "off: the stock ranking on the {improvement} tile"
        );
    }
}

/// The capital at its Housing works the hill and not the flat: the gene raises
/// the Mine under the citizen and leaves the idle flat's Farm at its stock
/// value.
#[test]
fn a_worked_hill_beats_an_unworked_farm() {
    let (mut game, capital, hill, flat) = capital_with_a_hill_and_a_flat("grassland");
    let housing = game.city_housing(&game.cities[&capital]);
    game.cities.get_mut(&capital).unwrap().pop = (housing.floor() as i32).max(1);
    works(&mut game, capital, &[hill]);
    assert!(
        game.city_housing_headroom(&game.cities[&capital]) <= 1.0,
        "fixture: the capital is at its Housing"
    );
    let strategy = GrandStrategy::Conquest;
    let stock = governor(false);
    let gene = governor(true);
    assert!(
        builder_value(&game, &gene, capital, hill, "mine", strategy)
            > builder_value(&game, &stock, capital, hill, "mine", strategy),
        "gene: the worked hill's Mine gains its premium"
    );
    assert_eq!(
        builder_value(&game, &gene, capital, flat, "farm", strategy),
        builder_value(&game, &stock, capital, flat, "farm", strategy),
        "gene: the idle flat's Farm keeps its stock value"
    );
    assert!(
        builder_value(&game, &gene, capital, hill, "mine", strategy)
            > builder_value(&game, &gene, capital, flat, "farm", strategy),
        "gene: the Mine under the citizen comes first"
    );
    assert_eq!(
        gene.worked_production_premium(&game, 0, flat, "farm", strategy),
        0.0,
        "a Farm adds no Production"
    );
    // The same hill with no citizen on it earns nothing.
    works(&mut game, capital, &[flat]);
    assert_eq!(
        gene.worked_production_premium(&game, 0, hill, "mine", strategy),
        0.0,
        "an idle hill pays no premium"
    );
}

/// The same lineage without a named victory, so no production-foundation
/// bonus is in play and the stock pricing is the printed one.
fn untargeted_governor(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if gene {
        ai.enable_builders_improve_the_worked_for_production();
    }
    ai
}

/// A starving capital with Housing to grow into keeps the stock pricing; a fed
/// capital working the same kind of hill takes the Mine.
#[test]
fn a_starving_city_keeps_the_stock_pricing() {
    let strategy = GrandStrategy::Expansion;
    let (mut game, capital, hill, flat) = capital_with_a_hill_and_a_flat("plains");
    works(&mut game, capital, &[hill, flat]);
    // Two citizens on two one-Food plains, with a Granary's Housing so the
    // city is short of Food, not of Housing.
    let city = game.cities.get_mut(&capital).unwrap();
    city.pop = 2;
    city.buildings.push(crate::name!("granary"));
    let surplus = game.city_yields(capital).food - 4.0;
    let headroom = game.city_housing_headroom(&game.cities[&capital]);
    assert!(
        surplus <= worked_production::WORKED_FOOD_SURPLUS_FLOOR && headroom > 1.0,
        "fixture: starving ({surplus}) with Housing to grow into ({headroom})"
    );
    let value = |game: &Game, ai: &AdvancedAi, pos: Pos, improvement: &str| {
        ai.production_foundation_improvement_value(game, 0, pos, improvement, strategy, 0.0)
    };
    let stock = untargeted_governor(false);
    let gene = untargeted_governor(true);
    assert_eq!(
        gene.worked_production_premium(&game, 0, hill, "mine", strategy),
        0.0,
        "a starving city pays no premium"
    );
    for (pos, improvement) in [(hill, "mine"), (flat, "farm")] {
        assert_eq!(
            value(&game, &gene, pos, improvement),
            value(&game, &stock, pos, improvement),
            "starving: the stock value of a {improvement}"
        );
    }
    // Fed: grassland, one citizen on the hill.
    let (mut fed, capital, hill, flat) = capital_with_a_hill_and_a_flat("grassland");
    works(&mut fed, capital, &[hill]);
    fed.cities.get_mut(&capital).unwrap().pop = 1;
    let surplus = fed.city_yields(capital).food - 2.0;
    assert!(
        surplus > worked_production::WORKED_FOOD_SURPLUS_FLOOR,
        "fixture: fed ({surplus})"
    );
    assert!(
        value(&fed, &gene, hill, "mine") > value(&fed, &gene, flat, "farm"),
        "fed: the worked hill's Mine comes first"
    );
}

/// See `WORKED_PRODUCTION_PREMIUM`: the lane's weight on the Mine's
/// Production (Apprenticeship's +1 included) times the census ratio, scaled
/// by the foundation shortfall.
#[test]
fn the_premium_prices_production_by_the_census_ratio() {
    let (mut game, capital, hill, _flat) = capital_with_a_hill_and_a_flat("grassland");
    game.cities.get_mut(&capital).unwrap().pop = 1;
    works(&mut game, capital, &[hill]);
    let strategy = GrandStrategy::Conquest;
    let gene = governor(true);
    let expected = |game: &Game| {
        let production = game.rules.improvements["mine"].yields.production
            + game.tree_effect(0, "mine_production");
        gene.yield_value(
            Yields {
                production,
                ..Yields::default()
            },
            strategy,
        ) * worked_production::WORKED_PRODUCTION_PREMIUM
            * (1.0
                + gene.city_production_foundation_shortfall(game, 0, capital)
                    * PRODUCTION_FOUNDATION_IMPROVEMENT_MULTIPLIER)
    };
    let premium = gene.worked_production_premium(&game, 0, hill, "mine", strategy);
    assert!(premium > 0.0, "fixture: the fed capital pays the premium");
    assert!((premium - expected(&game)).abs() < 1e-9);
    game.players[0].techs.insert(crate::name!("apprenticeship"));
    let upgraded = gene.worked_production_premium(&game, 0, hill, "mine", strategy);
    assert!(upgraded > premium, "Apprenticeship's +1 is priced");
    assert!((upgraded - expected(&game)).abs() < 1e-9);
    assert_eq!(
        gene.worked_production_premium(&game, 1, hill, "mine", strategy),
        0.0,
        "no premium on a tile another player's city owns"
    );
}

#[test]
fn science_campus_city_below_pop_15_prices_farm_housing_food_and_feudalism_adjacency() {
    let (mut g, capital, _hill, flat) = capital_with_a_hill_and_a_flat("grassland");
    crate::game::install_test_district(&mut g, capital, "campus");
    g.players[0].civics.insert(crate::name!("feudalism"));
    // Place two existing Farms adjacent to `flat` so a Farm at `flat` completes
    // a Feudalism triangle.
    let mut adj_placed = 0usize;
    for nbr in g.nbrs(flat) {
        if nbr != g.cities[&capital].pos && g.map.get(nbr).is_some_and(|t| t.district.is_none()) {
            let tile = g.map.tiles.get_mut(&nbr).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.improvement = Some(crate::name!("farm"));
            tile.owner_city = Some(capital);
            adj_placed += 1;
            if adj_placed == 2 {
                break;
            }
        }
    }
    assert_eq!(adj_placed, 2);

    let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
    sci.enable_builders_improve_the_worked_for_production();

    // Without a University (or below Pop 10), early Mines/Production are untouched.
    g.cities.get_mut(&capital).unwrap().pop = 8;
    assert_eq!(
        sci.worked_production_premium(&g, 0, flat, "farm", GrandStrategy::Science),
        0.0,
        "early Pop-8 city without a University must not divert Builders from Mines"
    );

    // Pop 12 content University city with tight housing (headroom < 2) gets
    // housing + Feudalism adjacency + Pop-15 growth premium on the Farm.
    g.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .extend([crate::name!("library"), crate::name!("university")]);
    // Give enough Amenities so Pop 12 stays content (surplus >= 0).
    crate::game::install_test_district(&mut g, capital, "entertainment_complex");
    g.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .extend([crate::name!("arena"), crate::name!("zoo")]);
    g.cities.get_mut(&capital).unwrap().pop = 12;
    g.board_written();
    assert!(
        g.city_amenity_surplus(&g.cities[&capital]) >= 0,
        "fixture: Pop-12 capital should be content"
    );
    let tight_farm = sci.worked_production_premium(&g, 0, flat, "farm", GrandStrategy::Science);
    assert!(
        tight_farm > 3.0,
        "Pop-12 content University city should prize Farm housing & triangle food toward Pop 15: {tight_farm}"
    );

    // Once the city reaches Pop 15 (Rationalism threshold met), the Pop-15
    // growth/housing premium turns off.
    g.cities.get_mut(&capital).unwrap().pop = 15;
    let pop15_farm = sci.worked_production_premium(&g, 0, flat, "farm", GrandStrategy::Science);
    assert_eq!(
        pop15_farm, 0.0,
        "Pop-15 Campus city no longer pays the Pop-15 Farm growth premium"
    );

    // Frozen legacy non-Science seats keep zero Farm premium; planning
    // non-Science seats also price Pop 10..14 Farm triangles & tight housing.
    g.cities.get_mut(&capital).unwrap().pop = 12;
    let mut legacy_dom = governor(true);
    legacy_dom.rival_rules_frozen = true;
    assert_eq!(
        legacy_dom.worked_production_premium(&g, 0, flat, "farm", GrandStrategy::Conquest),
        0.0
    );
    let dom = governor(true);
    assert!(
        dom.worked_production_premium(&g, 0, flat, "farm", GrandStrategy::Conquest) > 2.0,
        "planning Pop-12 Conquest city should price Feudalism Farm triangle & housing relief"
    );
}

#[test]
fn resource_housing_relief_lifts_tight_housing_pastures_across_all_lanes() {
    let (mut g, capital, _hill, flat) = capital_with_a_hill_and_a_flat("grassland");
    let housing = g.city_housing(&g.cities[&capital]);
    g.cities.get_mut(&capital).unwrap().pop = (housing.floor() as i32).max(3);
    g.map.tiles.get_mut(&flat).unwrap().resource = Some(crate::name!("sheep"));
    g.board_written();

    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_builders_improve_the_worked_for_production();
    assert!(
        culture.worked_production_premium(&g, 0, flat, "pasture", GrandStrategy::Culture) > 1.0,
        "tight-housing Culture city should boost +0.5 Housing resource Pastures"
    );

    let mut frozen = culture.clone();
    frozen.rival_rules_frozen = true;
    assert_eq!(
        frozen.worked_production_premium(&g, 0, flat, "pasture", GrandStrategy::Culture),
        0.0,
        "frozen rival chair keeps legacy pricing"
    );
}

#[test]
fn multi_slot_and_weighted_colonization_keeps_settler_card_active() {
    let mut g = Game::new_full(2, 32, 20, 94_411, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.current = 0;
    for (idx, pos) in [(4, 8), (10, 8), (16, 8), (22, 8)].into_iter().enumerate() {
        let s = g.spawn_test_unit("settler", 0, pos);
        g.apply(0, &Action::FoundCity { unit: s }).unwrap();
        let cid = g.player_city_ids(0)[idx];
        g.cities.get_mut(&cid).unwrap().pop = 2;
    }
    let cities = g.player_city_ids(0);
    g.players[0].civics.extend(
        [
            "code_of_laws",
            "craftsmanship",
            "early_empire",
            "political_philosophy",
        ]
        .map(Name::new),
    );
    // Classical Republic (2 Economic slots) with 1 city training a Settler:
    // even with 4 cities, Colonization must not be suppressed by Urban Planning.
    g.players[0].government = Some("classical_republic".into());
    g.cities.get_mut(&cities[0]).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    g.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_expansion_scales_with_difficulty();
    ai.enable_colonization_earns_its_slot_2();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: g.turn,
    };
    ai.advanced_policies(&mut g, 0, &plan);
    assert!(
        g.has_policy(0, "colonization"),
        "Classical Republic with 2 Economic slots should slot Colonization alongside Urban Planning"
    );
    assert!(
        g.has_policy(0, "urban_planning"),
        "Urban Planning should stay slotted in the second Economic slot"
    );
}
