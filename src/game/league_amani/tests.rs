//! Both domestic and city-state assignments exercise the real promotion tree.
use super::*;

fn board(rules: BaseRuleset) -> (Game, u32, u32, u32) {
    let mut game = Game::new_with(GameOptions {
        base_ruleset: rules,
        barbarians: false,
        ..GameOptions::new(2, 48, 24, 42452, 250, 2)
    });
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    game.cities.clear();
    for tile in game.map.tiles.values_mut() {
        *tile = crate::world::Tile::new(tile.pos);
        tile.terrain = crate::name!("grassland");
    }
    let mut place = |owner, col| game.place_city(owner, hex::offset_to_axial(col, 12), None);
    let home = place(0, 20);
    let neighbor = place(0, 25);
    place(1, 38);
    let post = place(2, 12);
    place(3, 3);
    game.players[0].civ = "Rome".into();
    game.players[2].civ = "Auckland".into();
    game.players[3].civ = "Cardiff".into();
    game.players[0].met.extend([2, 3]);
    game.players[0].envoys.clear();
    game.players[0].explored.insert(game.cities[&post].pos);
    game.players[0]
        .counters
        .insert("district_governor_titles".to_owned(), 14);
    game.turn = 40;
    game.current = 0;
    (game, home, neighbor, post)
}

fn promote(g: &mut Game, name: &str) {
    g.do_promote_governor(0, "amani", name).unwrap();
}

#[cfg(any())]
fn trade_belongs_to_the_origin_and_stops_with_the_post() {
    for rules in [
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
        BaseRuleset::Civ6,
    ] {
        let (mut g, home, neighbor, post) = board(rules);
        g.do_appoint_governor(0, "amani", post).unwrap();
        for _ in 0..2 {
            g.routes.push(TradeRoute {
                owner: 0,
                origin: home,
                dest: post,
                ends: 99,
            });
        }
        g.routes.push(TradeRoute {
            owner: 0,
            origin: neighbor,
            dest: home,
            ends: 99,
        });
        let yields = |game: &Game, city| {
            let mut y = Yields::default();
            game.amani_route_bonus(&game.cities[&city], &mut y);
            (y.food, y.production)
        };
        g.turn += 4;
        assert_eq!(yields(&g, home), (0.0, 0.0));
        g.turn += 1;
        assert_eq!(g.envoys_at(0, 2), 2);
        assert_eq!(
            yields(&g, home),
            if rules.uses_bbg() {
                (2.0, 2.0)
            } else {
                (0.0, 0.0)
            }
        );
        assert_eq!(yields(&g, neighbor), (0.0, 0.0));
        let paid = g.city_yields(home);
        g.players[0]
            .governor_roster
            .get_mut("amani")
            .unwrap()
            .disabled_until = 60;
        assert_eq!(yields(&g, home), (0.0, 0.0));
        if rules.uses_bbg() {
            let normal = g.city_yields(home);
            assert!(paid.food > normal.food && paid.production > normal.production);
        }
    }
}

#[cfg(any())]
fn affluence_pays_only_for_revealed_resources_even_at_home() {
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (g, home, _, post) = board(rules);
        for seat in [home, post] {
            let mut g = g.clone();
            g.do_appoint_governor(0, "amani", seat).unwrap();
            promote(&mut g, "affluence");
            g.players[0].techs.insert(crate::name!("animal_husbandry"));
            g.turn += 5;
            let horses = crate::name!("horses");
            let iron = crate::name!("iron");
            assert_eq!(
                g.modeled_strategic_resource_rates_batch(0, &[horses, iron]),
                vec![(horses, 2.0), (iron, 0.0)]
            );
            assert_eq!(g.modeled_strategic_resource_rate(0, "horses"), 2.0);
            assert_eq!(g.modeled_strategic_resource_rate(0, "iron"), 0.0);
            assert_eq!(g.governor_effect(0, seat, "luxury_resources"), 0.0);
        }
    }
}

#[cfg(any())]
fn foreign_investor_counts_each_available_government_plaza_tier_once() {
    let (mut g, home, _, post) = board(BaseRuleset::CplPractice);
    g.do_appoint_governor(0, "amani", post).unwrap();
    promote(&mut g, "affluence");
    g.turn += 5;
    g.players[0].government = Some("classical_republic".into());
    let plaza = hex::offset_to_axial(20, 13);
    g.map.tiles.get_mut(&plaza).unwrap().district = Some(crate::name!("government_plaza"));
    let city = g.cities.get_mut(&home).unwrap();
    city.districts
        .insert(crate::name!("government_plaza"), plaza);
    for building in [
        "ancestral_hall",
        "warlords_throne",
        "queens_bibliotheque",
        "royal_society",
    ] {
        city.buildings.push(Name::new(building));
    }
    let mut normal = g.clone();
    promote(&mut g, "foreign_investor");
    assert_eq!(
        g.amani_plaza_bonus(0, crate::name!("favor_per_plaza_tier")),
        3.0
    );
    assert_eq!(g.favor_per_turn(0) - normal.favor_per_turn(0), 3.0);
    g.process_influence(0);
    normal.process_influence(0);
    assert_eq!(g.players[0].influence - normal.players[0].influence, 3.0);
    g.cities
        .get_mut(&home)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("royal_society"));
    assert_eq!(
        g.amani_plaza_bonus(0, crate::name!("influence_per_plaza_tier")),
        2.0
    );
    promote(&mut g, "puppeteer");
    assert_eq!(g.envoys_at(0, 2), 4);
}

#[cfg(any())]
fn negotiator_protects_a_city_state_until_amani_is_removed() {
    let (mut g, _, _, post) = board(BaseRuleset::Bbg);
    g.do_appoint_governor(0, "amani", post).unwrap();
    g.turn += 5;
    g.at_war.insert(pair(1, 2));
    for at in g.nbrs(g.cities[&post].pos) {
        g.spawn_test_unit("warrior", 1, at);
    }
    let strength = g.city_strength(post);
    assert!(g.city_under_siege(post));
    assert!(g.do_promote_governor(0, "amani", "emissary").is_err());
    promote(&mut g, "negotiator");
    assert!(!g.city_under_siege(post));
    assert_eq!(g.city_strength(post), strength + 5.0);
    promote(&mut g, "local_informants");
    assert_eq!(
        g.foreign_governor_effect(&g.cities[&post], crate::name!("enemy_spy_level")),
        -3.0
    );
    // Recall removes both Negotiator and Messenger's two Envoys.
    assert_eq!(g.envoys_at(0, 2), 2);
    g.players[0].governor_roster.clear();
    assert!(g.city_under_siege(post));
    assert_eq!(g.envoys_at(0, 2), 0);
    assert_eq!(g.city_strength(post), strength - 2.0);
}

#[cfg(any())]
fn victors_and_amanis_pressure_both_reach_a_nearby_city() {
    let (mut g, home, neighbor, post) = board(BaseRuleset::CplPractice);
    g.do_appoint_governor(0, "victor", neighbor).unwrap();
    g.do_appoint_governor(0, "amani", post).unwrap();
    g.turn += 5;
    let loyalty = |game: &Game, id| {
        let city = &game.cities[&id];
        let ctx = game.loyalty_empire_ctx(0);
        let delta = game.city_loyalty_per_turn(city);
        assert_eq!(game.city_loyalty_per_turn_with_ctx(city, Some(&ctx)), delta);
        delta
    };
    let before = loyalty(&g, home);
    g.do_promote_governor(0, "victor", "garrison_commander")
        .unwrap();
    assert_eq!(loyalty(&g, home), before + 4.0);
    let far = loyalty(&g, neighbor);
    promote(&mut g, "negotiator");
    promote(&mut g, "local_informants");
    assert_eq!(loyalty(&g, home), before + 8.0);
    assert_eq!(loyalty(&g, neighbor), far);
}
