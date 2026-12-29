//! Compare a city-state's suzerain ability in the two BBG profiles with
//! the same position in Gathering Storm. Keep envoy tiers fixed.
use super::*;

const PROFILES: [BaseRuleset; 3] = [
    BaseRuleset::Civ6,
    BaseRuleset::Bbg,
    BaseRuleset::CplPractice,
];

fn board(rules: BaseRuleset) -> (Game, [u32; 3], usize) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: rules,
        civs: vec!["LEADER_TRAJAN".into(), "LEADER_CLEOPATRA".into()],
        randomize_civs: true,
        barbarians: false,
        ..GameOptions::new(2, 34, 22, 89131, 250, 0)
    });
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.cities.clear();
    for t in g.map.tiles.values_mut() {
        *t = crate::world::Tile::new(t.pos);
        t.terrain = crate::name!("grassland");
    }
    g.map.clear_rivers();
    let minor = add_city_state(&mut g, "Hattusa");
    let cities = [
        g.place_city(0, (5, 7), None),
        g.place_city(1, (11, 7), None),
        g.place_city(minor, (8, 13), None),
    ];
    g.record_contact(0, minor);
    g.record_contact(0, 1);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    make_suzerain(&mut g, 0, minor);
    g.turn = 42;
    (g, cities, minor)
}

#[cfg(any())]
fn geneva_replaces_peacetime_science_with_eurekas_only() {
    for rules in PROFILES {
        let (mut g, [home, ..], minor) = board(rules);
        let peace = g.city_yields(home).science;
        let credit = |g: &Game| g.node_boost_credit(0, crate::name!("scientific_theory"), true);
        let civic = |g: &Game| g.node_boost_credit(0, crate::name!("civil_service"), false);
        let (base, inspiration) = (credit(&g), civic(&g));
        g.players[minor].civ = "Geneva".into();
        assert_close(
            g.city_yields(home).science,
            peace * if rules.uses_bbg() { 1.0 } else { 1.15 },
        );
        let boosted = credit(&g);
        assert_eq!(boosted > base, rules.uses_bbg());
        assert_close(civic(&g), inspiration);
        g.at_war.insert(pair(0, 1));
        assert_close(g.city_yields(home).science, peace);
        assert_close(credit(&g), boosted);
        g.set_envoys(1, minor, 3);
        assert_close(credit(&g), base);
    }
}

#[cfg(any())]
fn zanzibar_delays_only_cloves_and_hattusa_keeps_paying_for_worked_iron() {
    for rules in PROFILES {
        let (mut g, [home, ..], minor) = board(rules);
        let iron = crate::name!("iron");
        let pos = owned_non_center_site(&g, home);
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.resource = Some(iron);
        tile.improvement = Some(crate::name!("mine"));
        assert_close(g.strategic_resource_rate(0, "iron"), 0.0);
        g.players[0].techs.insert(crate::name!("bronze_working"));
        let with = g.strategic_resource_rate(0, "iron");
        assert!(with > 0.0);
        assert_close(
            g.modeled_strategic_resource_rates_batch(0, &[iron])[0].1,
            with,
        );
        g.players[minor].civ = "Zanzibar".into();
        let without = g.strategic_resource_rate(0, "iron");
        assert_close(with - without, if rules.uses_bbg() { 2.0 } else { 0.0 });
        assert!(g.amenity_kinds(0).contains(&crate::name!("cinnamon")));
        assert_eq!(
            g.amenity_kinds(0).contains(&crate::name!("cloves")),
            !rules.uses_bbg()
        );
        g.players[0].techs.insert(crate::name!("banking"));
        assert!(g.amenity_kinds(0).contains(&crate::name!("cloves")));
    }
}

#[cfg(any())]
fn mexico_city_and_jerusalem_pay_matching_active_districts() {
    for rules in PROFILES {
        let (mut g, [home, ..], minor) = board(rules);
        let aqueduct = install_district(&mut g, home, "aqueduct");
        let holy = install_district(&mut g, home, "holy_site");
        let amenities = |g: &Game| g.city_local_amenities(&g.cities[&home]);
        let before = amenities(&g);
        g.players[minor].civ = "Mexico City".into();
        assert_eq!(amenities(&g) - before, i64::from(rules.uses_bbg()));
        g.map.tiles.get_mut(&aqueduct).unwrap().pillaged = true;
        let damaged = amenities(&g);
        g.players[minor].civ = "Hattusa".into();
        assert_eq!(damaged, amenities(&g));
        let gold = |g: &Game| g.city_yields(home).gold;
        for damaged in [false, true] {
            g.map.tiles.get_mut(&holy).unwrap().pillaged = damaged;
            let before = gold(&g);
            g.players[minor].civ = "Jerusalem".into();
            assert_close(
                gold(&g) - before,
                if rules.uses_bbg() && !damaged {
                    1.0
                } else {
                    0.0
                },
            );
            g.players[minor].civ = "Hattusa".into();
        }
    }
}

#[cfg(any())]
fn nan_madol_excludes_the_center_and_infrastructure_and_scales_at_exploration() {
    for rules in PROFILES {
        let (mut g, [home, ..], minor) = board(rules);
        g.players[minor].civ = "Nan Madol".into();
        let coast = (6, 7);
        let before = g.city_yields(home).culture;
        g.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
        assert_close(
            g.city_yields(home).culture - before,
            if rules.uses_bbg() { 0.0 } else { 2.0 },
        );
        let at = (6, 6);
        let bonus = |g: &Game, district: &str| {
            let mut without = g.clone();
            without.players[minor].civ = "Kumasi".into();
            g.district_yields(Name::new(district), at).culture
                - without.district_yields(Name::new(district), at).culture
        };
        for other in [
            "aqueduct",
            "bath",
            "canal",
            "dam",
            "neighborhood",
            "spaceport",
        ] {
            assert_close(bonus(&g, other), if rules.uses_bbg() { 0.0 } else { 2.0 });
        }
        assert_close(
            bonus(&g, "campus"),
            if rules.uses_bbg() { 1.0 } else { 2.0 },
        );
        g.players[0].civics.insert(crate::name!("exploration"));
        assert_close(bonus(&g, "campus"), 2.0);
    }
}

fn route(origin: u32, dest: u32) -> TradeRoute {
    TradeRoute {
        owner: 0,
        origin,
        dest,
        ends: 62,
    }
}

#[cfg(any())]
fn flat_faith_and_international_bonuses_reach_previews_and_actual_routes() {
    for rules in PROFILES {
        let (mut g, [home, abroad, state], minor) = board(rules);
        let local = g.place_city(0, (10, 13), None);
        let extra = if rules.uses_bbg() { 2.0 } else { 0.0 };
        for dest in [abroad, state, local] {
            let r = route(home, dest);
            let baseline = g.whole_route_yields(&r);
            let mut as_patron = |name: &str| {
                g.players[minor].civ = name.into();
                let result = g.whole_route_yields(&r);
                g.players[minor].civ = "Hattusa".into();
                result
            };
            assert_close(as_patron("Chinguetti").faith - baseline.faith, 2.0 * extra);
            let from_abroad = if dest == local { 0.0 } else { extra };
            assert_close(as_patron("Mogadishu").gold - baseline.gold, from_abroad);
            assert_close(
                as_patron("Singapore").production - baseline.production,
                from_abroad,
            );
            assert_close(
                as_patron("Kumasi").culture - baseline.culture,
                if dest == state { extra } else { 0.0 },
            );
        }
        let second = g.place_city(1, (16, 7), None);
        g.routes.push(route(home, abroad));
        g.routes.push(route(home, second));
        g.routes.push(route(home, state));
        let base = g.city_yields(home).production;
        g.players[minor].civ = "Singapore".into();
        assert_close(
            g.city_yields(home).production - base,
            if rules.uses_bbg() { 6.0 } else { 2.0 },
        );
    }
}

#[cfg(any())]
fn venice_kumasi_and_samarkand_pay_the_correct_side_of_the_route() {
    for rules in PROFILES {
        let (mut g, [home, abroad, state], minor) = board(rules);
        let pos = owned_non_center_site(&g, abroad);
        g.map.tiles.get_mut(&pos).unwrap().resource = Some(crate::name!("silk"));
        install_district(&mut g, home, "campus");
        let outgoing = route(home, abroad);
        let cs = route(home, state);
        let gold = g.whole_route_yields(&outgoing).gold;
        let before = g.whole_route_yields(&cs);
        g.players[minor].civ = "Kumasi".into();
        let kumasi = g.whole_route_yields(&cs);
        assert_close(
            kumasi.culture - before.culture,
            if rules.uses_bbg() { 3.0 } else { 2.0 },
        );
        assert_close(kumasi.gold - before.gold, 1.0);
        g.players[minor].civ = "Venice".into();
        assert_close(
            g.whole_route_yields(&outgoing).gold - gold,
            if rules.uses_bbg() { 2.0 } else { 1.0 },
        );
        g.players[minor].civ = "Samarkand".into();
        let before = g.whole_route_yields(&outgoing);
        let plot = g.cities[&home]
            .owned_tiles
            .iter()
            .copied()
            .find(|&p| p != g.cities[&home].pos && g.map.tiles[&p].district.is_none())
            .unwrap();
        g.map.tiles.get_mut(&plot).unwrap().improvement = Some(crate::name!("trading_dome"));
        let with = g.whole_route_yields(&outgoing);
        assert_close(
            with.gold - before.gold,
            if rules.uses_bbg() { 2.0 } else { 1.0 },
        );
        assert_close(
            with.faith - before.faith,
            if rules.uses_bbg() { 1.0 } else { 0.0 },
        );
        g.map.tiles.get_mut(&plot).unwrap().pillaged = true;
        assert_close(g.whole_route_yields(&outgoing).gold, before.gold);
    }
}

#[cfg(any())]
fn mogadishu_on_land_and_anshan_for_the_two_eleanors() {
    for rules in PROFILES {
        let (mut g, [home, ..], minor) = board(rules);
        let near = g.place_city(0, (5, 11), None);
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        g.at_war.insert(pair(0, 1));
        let trader = g.spawn_test_unit("trader", 0, g.cities[&home].pos);
        g.do_trade_route(0, trader, near).unwrap();
        // The trader leaves its home tile at the end of its owner's turn.
        g.current = 1;
        assert_eq!(g.traders_open_to(1).len(), 1);
        g.players[minor].civ = "Mogadishu".into();
        assert_eq!(g.traders_open_to(1).is_empty(), rules.uses_bbg());

        g.grant_great_work(0, "writing", 0, "test");
        for (leader, eleanor) in [
            ("LEADER_ELEANOR_ENGLAND", true),
            ("LEADER_ELEANOR_FRANCE", true),
            ("LEADER_CATHERINE_DE_MEDICI", false),
        ] {
            Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
                .insert(0, leader.into());
            g.players[minor].civ = "Hattusa".into();
            let science = g.city_yields(home).science;
            g.players[minor].civ = "Anshan".into();
            assert_close(
                g.city_yields(home).science - science,
                if rules.uses_bbg() && eleanor {
                    0.0
                } else {
                    2.0
                },
            );
        }
    }
}

#[cfg(any())]
fn johannesburg_counts_improved_classes_and_each_of_its_technology_grants() {
    for rules in PROFILES {
        let (mut g, [home, ..], minor) = board(rules);
        let center = g.cities[&home].pos;
        let sites = g.nbrs(center);
        for (pos, resource, improvement) in [
            (sites[0], "wheat", "farm"),
            (sites[1], "cattle", "pasture"),
            (sites[2], "wheat", "farm"),
            (sites[3], "iron", "mine"),
            (sites[4], "silk", "plantation"),
        ] {
            let plot = g.map.tiles.get_mut(&pos).unwrap();
            plot.resource = Some(Name::new(resource));
            plot.improvement = Some(Name::new(improvement));
        }
        g.map.tiles.get_mut(&sites[4]).unwrap().pillaged = true;
        let paid = |g: &Game| {
            let mut patron = g.clone();
            patron.players[minor].civ = "Johannesburg".into();
            patron.city_yields(home).production - g.city_yields(home).production
        };
        let expect = |g: &Game, league, stock| {
            assert_close(paid(g), if rules.uses_bbg() { league } else { stock });
        };
        // Two different bonus resources, a duplicate and hidden Iron.
        expect(&g, 1.0, 2.0);
        g.players[0].techs.insert(crate::name!("bronze_working"));
        expect(&g, 2.0, 3.0);
        g.map.tiles.get_mut(&sites[4]).unwrap().pillaged = false;
        expect(&g, 3.0, 4.0);
        let mut ballistics = g.clone();
        ballistics.players[0]
            .techs
            .insert(crate::name!("ballistics"));
        expect(&ballistics, 6.0, 4.0);
        g.players[0].techs.insert(crate::name!("industrialization"));
        expect(&g, 6.0, 8.0);
        g.players[0].techs.insert(crate::name!("ballistics"));
        expect(&g, 9.0, 8.0);
    }
}
