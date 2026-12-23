use super::*;
use std::sync::Arc;

#[cfg(any())]
fn only_a_priced_appeal_effect_reads_the_site() {
    let mut game = Game::new_full(2, 24, 16, 27_132, 40, 0, false);
    let site = (8, 8);
    let ai = AdvancedAi::new();
    for reported in [-3, 7] {
        Arc::make_mut(&mut game.observed_appeal).insert(site, reported);
        for (job, strategy, uses_appeal) in [
            ("farm", GrandStrategy::Culture, false),
            ("mine", GrandStrategy::Science, false),
            ("ski_resort", GrandStrategy::Science, false),
            ("ski_resort", GrandStrategy::Culture, true),
            ("seaside_resort", GrandStrategy::Science, true),
            ("seaside_resort", GrandStrategy::Culture, true),
        ] {
            let lazy = OnceCell::new();
            let eager = OnceCell::from(f64::from(reported.max(0)));
            let price =
                |cell| ai.improvement_value_with_appeal(&game, 0, site, job, strategy, cell);
            assert_eq!(price(&lazy).to_bits(), price(&eager).to_bits());
            assert_eq!(lazy.get().is_some(), uses_appeal, "{job}");
            if uses_appeal {
                assert_eq!(lazy.get(), eager.get());
            }
        }
    }
}

#[cfg(any())]
fn a_plot_no_citizen_can_work_is_worth_only_what_pays_unworked() {
    // Civilization VI: borders reach ring 5, citizens work out to ring 3.
    // A Farm in the fourth ring is a wasted charge; a Plantation there
    // still opens its luxury.
    let mut game = Game::new_full(1, 30, 20, 61_404, 40, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    let center = game.cities[&city].pos;
    let mut ring = |d: i32| {
        let p = game
            .map
            .disk(center, d)
            .into_iter()
            .find(|&p| game.wdist(center, p) == d && game.map.tiles[&p].owner_city.is_none())
            .unwrap();
        let tile = game.map.tiles.get_mut(&p).unwrap();
        tile.owner_city = Some(city);
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        game.cities.get_mut(&city).unwrap().owned_tiles.push(p);
        p
    };
    let near = ring(3);
    let far = ring(4);
    game.board_written();
    let ai = AdvancedAi::new();
    let farm = |g: &Game, p| {
        ai.improvement_value_with_appeal(g, 0, p, "farm", GrandStrategy::Science, &OnceCell::new())
    };
    assert!(farm(&game, near) > 0.0);
    assert_eq!(farm(&game, far), 0.0);
    // The luxury still counts beyond the worked rings.
    game.map.tiles.get_mut(&far).unwrap().resource = Some(crate::name!("citrus"));
    game.board_written();
    let plantation = ai.improvement_value_with_appeal(
        &game,
        0,
        far,
        "plantation",
        GrandStrategy::Science,
        &OnceCell::new(),
    );
    assert!(plantation >= 14.0, "{plantation}");
}
