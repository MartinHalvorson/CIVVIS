use super::*;

fn wonder_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 9311, 200, 0, false);
    g.players[0].civ = "Rome".into();
    let c1 = g.found_city_for(0, (5, 5), Some("Rome".into()));
    let _c2 = g.found_city_for(0, (9, 5), Some("Antium".into()));
    let _c3 = g.found_city_for(0, (5, 9), Some("Cumae".into()));
    g.cities.get_mut(&c1).unwrap().pop = 8;
    (g, c1)
}

#[test]
fn off_by_default_returns_zero() {
    let (g, c1) = wonder_board();
    let ai = AdvancedAi::new();
    let col = &g.rules.wonders["colosseum"];
    assert_eq!(
        ai.regional_and_terrain_wonder_bonus(&g, 0, c1, col, GrandStrategy::Science),
        0.0
    );
}

#[test]
fn colosseum_prices_regional_amenity_and_culture_across_covered_cities() {
    let (g, c1) = wonder_board();
    let mut ai = AdvancedAi::new();
    ai.enable_wonders_price_empire_multipliers_and_policy_slots();
    let col = &g.rules.wonders["colosseum"];
    let bonus = ai.regional_and_terrain_wonder_bonus(&g, 0, c1, col, GrandStrategy::Science);
    assert!(
        bonus > 350.0,
        "Colosseum covering 3 cities should earn strong regional Amenity + Culture bonus (got {bonus:.1})"
    );
}

#[test]
fn etemenanki_scales_strongly_with_owned_marshes() {
    let (mut g, c1) = wonder_board();
    let mut ai = AdvancedAi::new();
    ai.enable_wonders_price_empire_multipliers_and_policy_slots();
    let etem = &g.rules.wonders["etemenanki"];
    let no_marsh = ai.regional_and_terrain_wonder_bonus(&g, 0, c1, etem, GrandStrategy::Science);

    for p in [(6, 5), (4, 5), (5, 6), (6, 4)] {
        if !g.cities[&c1].owned_tiles.contains(&p) {
            g.cities.get_mut(&c1).unwrap().owned_tiles.push(p);
        }
        let t = g.map.tiles.get_mut(&p).unwrap();
        t.owner_city = Some(c1);
        t.terrain = Name::new("grassland");
        t.hills = false;
        t.feature = Some(crate::name!("marsh"));
    }
    let with_marsh = ai.regional_and_terrain_wonder_bonus(&g, 0, c1, etem, GrandStrategy::Science);
    assert!(
        with_marsh > no_marsh + 400.0,
        "Etemenanki with 4 Marshes ({with_marsh:.1}) must far outscore 0 Marshes ({no_marsh:.1})"
    );
}
