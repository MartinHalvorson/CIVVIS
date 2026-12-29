use super::*;

/// Two seats on flat grass of one continent, a city each: seat 0's at (10, 12)
/// and seat 1's at (30, 12). Nobody has a unit.
fn board(civ: &str, leader: Option<&str>) -> (Game, u32) {
    board_in(civ, leader, BaseRuleset::Civ6)
}

fn board_in(civ: &str, leader: Option<&str>, base_ruleset: BaseRuleset) -> (Game, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 60, 24, 77_310, 200, 0)
    });
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        tile.continent = Some(1);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = civ.to_string();
    g.players[1].civ = "Egypt".to_string();
    if let Some(leader) = leader {
        Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
            .insert(0, leader.to_string());
    }
    let capital = g.place_city(0, (10, 12), None);
    g.place_city(1, (30, 12), None);
    (g, capital)
}

fn give_district(g: &mut Game, cid: u32, district: &str, step: usize) {
    let pos = g.nbrs(g.cities[&cid].pos)[step];
    g.map.tiles.get_mut(&pos).unwrap().district = Some(Name::new(district));
    let city = g.cities.get_mut(&cid).unwrap();
    city.districts.insert(Name::new(district), pos);
}

fn give_building(g: &mut Game, cid: u32, building: &str) {
    let city = g.cities.get_mut(&cid).unwrap();
    city.buildings.push(Name::new(building));
}

fn points(g: &Game, kind: &str) -> f64 {
    let earned = g.great_person_points_per_turn(0);
    earned.get(kind).copied().unwrap_or(0.0)
}

#[cfg(any())]
fn a_wonder_teaches_china_something_of_its_own_era() {
    let taught = |civ: &str| {
        let (mut g, _) = board(civ, None);
        g.players[0].boosted_techs.clear();
        g.players[0].boosted_civics.clear();
        g.wonder_teaches_china(0, "pyramids");
        let era = g.wonder_era("pyramids");
        let player = &g.players[0];
        assert!(player
            .boosted_techs
            .iter()
            .all(|tech| g.rules.techs[tech].era == era));
        assert!(player
            .boosted_civics
            .iter()
            .all(|civic| g.rules.civics[civic].era == era));
        (player.boosted_techs.len(), player.boosted_civics.len())
    };
    assert_eq!(taught("China"), (1, 1));
    assert_eq!(taught("Rome"), (0, 0));
}

#[cfg(any())]
fn phoenicia_starts_with_the_eureka_of_writing() {
    let knows = |civ: &str| {
        let (g, _) = board(civ, None);
        let writing = crate::name!("writing");
        g.players[0].boosted_techs.contains(&writing)
    };
    assert!(knows("Phoenicia"));
    assert!(!knows("Rome"));
}

#[cfg(any())]
fn a_phoenician_colony_on_the_home_coast_is_always_loyal() {
    let site = (20, 12);
    let loyal = |civ: &str, water: bool, continent: usize, founder: usize| {
        let (mut g, _) = board(civ, None);
        g.map.tiles.get_mut(&site).unwrap().continent = Some(continent);
        if water {
            let shore = g.nbrs(site)[0];
            g.map.tiles.get_mut(&shore).unwrap().terrain = crate::name!("coast");
        }
        g.is_loyal_colony(0, founder, site)
    };
    assert!(loyal("Phoenicia", true, 1, 0));
    assert!(!loyal("Phoenicia", false, 1, 0), "inland");
    assert!(!loyal("Phoenicia", true, 2, 0), "another continent");
    assert!(!loyal("Phoenicia", true, 1, 1), "somebody else founded it");
    assert!(!loyal("Rome", true, 1, 0));
}

#[cfg(any())]
fn didos_plaza_and_each_building_in_it_bring_a_trade_route() {
    let routes = |civ: &str, leader: Option<&str>| {
        let (mut g, capital) = board(civ, leader);
        let none = g.founder_of_carthage_trade_routes(0);
        give_district(&mut g, capital, "government_plaza", 0);
        let plaza = g.founder_of_carthage_trade_routes(0);
        give_building(&mut g, capital, "ancestral_hall");
        (none, plaza, g.founder_of_carthage_trade_routes(0))
    };
    assert_eq!(routes("Phoenicia", None), (0, 1, 2));
    assert_eq!(routes("Phoenicia", Some("LEADER_AHIRAM")), (0, 0, 0));
    assert_eq!(routes("Rome", None), (0, 0, 0));
}

#[cfg(any())]
fn sweden_and_byzantium_earn_their_own_great_person_points() {
    let earned = |civ: &str| {
        let (mut g, capital) = board(civ, None);
        for (step, district) in ["campus", "industrial_zone", "holy_site"]
            .iter()
            .enumerate()
        {
            give_district(&mut g, capital, district, step);
        }
        give_building(&mut g, capital, "university");
        give_building(&mut g, capital, "factory");
        ["scientist", "engineer", "prophet"].map(|kind| points(&g, kind))
    };
    let [scientist, engineer, prophet] = earned("Rome");
    assert_eq!(earned("Sweden"), [scientist + 1.0, engineer + 1.0, prophet]);
    assert_eq!(earned("Byzantium"), [scientist, engineer, prophet + 1.0]);
}

#[cfg(any())]
fn league_sweden_rewards_each_working_building_and_grants_twenty_favor() {
    for base in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        for plant in ["coal_power_plant", "oil_power_plant", "nuclear_power_plant"] {
            let (mut g, cid) = board_in("Sweden", None, base);
            give_district(&mut g, cid, "campus", 0);
            give_district(&mut g, cid, "industrial_zone", 1);
            for building in [
                "library",
                "university",
                "research_lab",
                "workshop",
                "factory",
                plant,
            ] {
                give_building(&mut g, cid, building);
            }
            let bonus = |g: &mut Game| {
                let earned = |g: &Game| [points(g, "scientist"), points(g, "engineer")];
                g.players[0].civ = "Rome".into();
                let ordinary = earned(g);
                g.players[0].civ = "Sweden".into();
                let swedish = earned(g);
                [swedish[0] - ordinary[0], swedish[1] - ordinary[1]]
            };
            assert_eq!(bonus(&mut g), [3.0, 3.0]);
            g.cities
                .get_mut(&cid)
                .unwrap()
                .pillaged_buildings
                .insert(Name::new(plant));
            assert_eq!(bonus(&mut g), [3.0, 2.0]);
            g.cities
                .get_mut(&cid)
                .unwrap()
                .pillaged_buildings
                .insert(crate::name!("library"));
            assert_eq!(bonus(&mut g), [2.0, 2.0]);
            let before = g.players[0].diplomatic_favor;
            g.award_nobel_favor(0);
            assert_eq!(
                g.players[0].diplomatic_favor - before,
                g.one_time_yield(20.0)
            );
        }
    }
}

#[cfg(any())]
fn league_spain_uses_distance_instead_of_a_continent_and_grants_no_builder() {
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        for (distance, abroad) in [(7, true), (8, false), (9, true), (6, false)] {
            let (mut g, _) = board_in("Spain", None, base);
            let pos = (10 + distance, 12);
            if abroad {
                g.map.tiles.get_mut(&pos).unwrap().continent = Some(2);
            }
            let cid = g.place_city(0, pos, None);
            g.new_city_gifts(0, cid);
            let campus = Item::District {
                district: crate::name!("campus"),
                pos: g.nbrs(pos)[0],
            };
            let qualifies = if base.uses_bbg() {
                distance >= 8
            } else {
                abroad
            };
            assert_eq!(
                g.item_prod_mult(0, cid, Some(&campus)),
                if qualifies { 1.25 } else { 1.0 }
            );
            assert_eq!(
                builders_at(&g, pos),
                usize::from(!base.uses_bbg() && abroad)
            );
        }
    }
}

#[cfg(any())]
fn a_great_person_brings_sweden_favor_by_the_games_speed() {
    let favor = |civ: &str| {
        let (mut g, _) = board(civ, None);
        let before = g.players[0].diplomatic_favor;
        g.award_nobel_favor(0);
        (
            g.players[0].diplomatic_favor - before,
            g.one_time_yield(50.0),
        )
    };
    let (paid, due) = favor("Sweden");
    assert_eq!(paid, due);
    assert!(due > 0.0);
    assert_eq!(favor("Rome").0, 0.0);
}

#[cfg(any())]
fn lincolns_industrial_zone_is_loyal_and_raises_a_melee_unit() {
    let run = |civ: &str, leader: Option<&str>, district: &str| {
        let (mut g, capital) = board(civ, leader);
        give_district(&mut g, capital, district, 0);
        g.emancipation_raises_a_unit(0, capital, Name::new(district));
        let raised: Vec<String> = g
            .player_unit_ids(0)
            .into_iter()
            .map(|uid| {
                g.rules.units[g.units[&uid].kind]
                    .promotion_class
                    .to_string()
            })
            .collect();
        (g.lincolns_loyalty(0, &g.cities[&capital]), raised)
    };
    let melee = vec!["melee".to_string()];
    assert_eq!(run("America", None, "industrial_zone"), (3.0, melee));
    assert_eq!(run("America", None, "campus"), (0.0, vec![]));
    assert_eq!(
        run("America", Some("LEADER_T_ROOSEVELT"), "industrial_zone"),
        (0.0, vec![])
    );
    assert_eq!(run("Rome", None, "industrial_zone"), (0.0, vec![]));
}

#[cfg(any())]
fn each_working_plantation_costs_lincolns_city_two_loyalty() {
    let lost = |civ: &str, leader: Option<&str>| {
        let (mut g, capital) = board(civ, leader);
        let around = g.nbrs((10, 12));
        let before = g.city_loyalty_per_turn(&g.cities[&capital]);
        [0, 1, 1].map(|step: usize| {
            let tile = g.map.tiles.get_mut(&around[step]).unwrap();
            // The second pass over a Plantation pillages it.
            tile.pillaged = tile.improvement.is_some();
            tile.improvement = Some(crate::name!("plantation"));
            g.city_loyalty_per_turn(&g.cities[&capital]) - before
        })
    };
    assert_eq!(lost("America", None), [-2.0, -4.0, -2.0]);
    assert_eq!(lost("America", Some("LEADER_T_ROOSEVELT")), [0.0; 3]);
    assert_eq!(lost("Rome", None), [0.0; 3]);
}

#[cfg(any())]
fn a_unit_lincoln_raises_is_stronger_and_needs_no_resource() {
    let (mut g, capital) = board("America", None);
    let trained = g.spawn_unit("warrior", 0, (20, 12));
    give_district(&mut g, capital, "industrial_zone", 0);
    g.emancipation_raises_a_unit(0, capital, crate::name!("industrial_zone"));
    let raised = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| *uid != trained)
        .expect("the district raises a unit");
    let strength = |g: &Game, uid: u32| g.leader_unit_strength(&g.units[&uid]);
    assert!(g.units[&raised].free_upkeep && !g.units[&trained].free_upkeep);
    assert_eq!((strength(&g, raised), strength(&g, trained)), (5.0, 0.0));
    // The ability is the unit's, and only Lincoln's melee units have it.
    g.units.get_mut(&raised).unwrap().kind = crate::name!("knight");
    assert_eq!(strength(&g, raised), 0.0);
}

/// Builders standing in or beside the city at `pos`.
fn builders_at(g: &Game, pos: Pos) -> usize {
    g.units
        .values()
        .filter(|unit| unit.kind == "builder" && g.wdist(unit.pos, pos) <= 1)
        .count()
}

#[cfg(any())]
fn six_sky_and_philip_find_a_builder_in_the_cities_their_rows_name() {
    // Five tiles from the Capital, then ten; both on its continent.
    for (civ, near, far) in [("Maya", 1, 0), ("Spain", 0, 0), ("Egypt", 0, 0)] {
        let (mut g, _) = board(civ, None);
        for (pos, expected) in [((15, 12), near), ((20, 12), far)] {
            let city = g.place_city(0, pos, None);
            g.new_city_gifts(0, city);
            assert_eq!(builders_at(&g, pos), expected, "{civ} at {pos:?}");
        }
        // The same land as another continent.
        for tile in g.map.tiles.values_mut() {
            if tile.pos.0 >= 22 {
                tile.continent = Some(2);
            }
        }
        let city = g.place_city(0, (24, 12), None);
        g.new_city_gifts(0, city);
        assert_eq!(
            builders_at(&g, (24, 12)),
            usize::from(civ == "Spain"),
            "{civ} overseas"
        );
    }
}

#[cfg(any())]
fn romes_new_cities_have_a_road_to_the_capital() {
    for (civ, road) in [("Rome", true), ("Egypt", false)] {
        let (mut g, _) = board(civ, None);
        let near = g.place_city(0, (15, 12), None);
        g.new_city_gifts(0, near);
        for x in 11..15 {
            assert_eq!(g.map.tiles[&(x, 12)].road > 0, road, "{civ} at {x}");
        }
        // Sixteen tiles away is beyond a Trade Route, but not past the Trading
        // Post that every city of Rome's has.
        let beyond = g.place_city(0, (26, 12), None);
        g.new_city_gifts(0, beyond);
        assert_eq!(g.map.tiles[&(20, 12)].road > 0, road, "{civ}");
        let (mut g, _) = board(civ, None);
        let alone = g.place_city(0, (26, 12), None);
        g.new_city_gifts(0, alone);
        assert_eq!(g.map.tiles[&(20, 12)].road, 0, "{civ}");
    }
}

#[cfg(any())]
fn the_oracle_adds_to_one_class_in_each_district() {
    let (mut g, cid) = board("Egypt", None);
    for (step, district) in ["theater_square", "campus"].into_iter().enumerate() {
        give_district(&mut g, cid, district, step);
    }
    let kinds = ["writer", "artist", "musician", "scientist"];
    let before = kinds.map(|kind| points(&g, kind));
    let site = g.nbrs((10, 12))[3];
    let oracle = crate::name!("oracle");
    g.map.tiles.get_mut(&site).unwrap().wonder = Some(oracle);
    let city = g.cities.get_mut(&cid).unwrap();
    city.wonders.insert(oracle, site);
    let after = kinds.map(|kind| points(&g, kind));
    for (at, (kind, more)) in kinds.into_iter().zip([2.0, 0.0, 0.0, 2.0]).enumerate() {
        assert_eq!(after[at] - before[at], more, "{kind}");
    }
}

/// Four Faces of Peace: in 27 live games of Canada the host refused every war
/// on a rival nobody had denounced, 17,059 turns of 17,059, and in the games
/// against Canada 1,400 of 1,400.
#[cfg(any())]
fn canada_declares_no_surprise_war_and_suffers_none() {
    for (canada, victim) in [(0, 1), (1, 0)] {
        let (mut g, _) = board("Rome", None);
        g.players[canada].civ = "Canada".to_string();
        g.record_contact(0, 1);
        assert!(g.apply(0, &Action::DeclareWar { player: 1 }).is_err());
        assert!(!g
            .legal_actions(0)
            .contains(&Action::DeclareWar { player: 1 }));
        assert!(!g.is_at_war(canada, victim));
    }
    let (mut g, _) = board("Rome", None);
    g.record_contact(0, 1);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();

    // A denouncement five turns old gives the reason a formal war needs.
    let (mut g, _) = board("Canada", None);
    g.record_contact(0, 1);
    g.apply(0, &Action::Denounce { player: 1 }).unwrap();
    g.turn += 10;
    let formal = Action::DeclareWarWithCasusBelli {
        player: 1,
        casus_belli: "formal_war".into(),
    };
    assert!(g.legal_actions(0).contains(&formal));
}

#[cfg(any())]
fn canada_is_paid_double_for_an_emergency() {
    for (civ, favor) in [("Canada", 200.0), ("Rome", 100.0)] {
        assert_eq!(board(civ, None).0.emergency_favor(0, 100.0), favor, "{civ}");
    }
}

/// Live, 76 of 81 rivals stood at one level on the turn Catherine met them, and
/// 103 of 131 at none on the turn Eleanor's France did.
#[cfg(any())]
fn catherine_sees_one_level_more_of_everybody_she_has_met() {
    for (leader, levels) in [
        (None, 1.0),
        (Some("LEADER_CATHERINE_DE_MEDICI"), 1.0),
        (Some("LEADER_ELEANOR_FRANCE"), 0.0),
        (Some("LEADER_CATHERINE_DE_MEDICI_ALT"), 0.0),
    ] {
        let (mut g, _) = board("France", leader);
        assert_eq!(g.diplomatic_visibility(0, 1), 0.0, "nobody met");
        g.record_contact(0, 1);
        assert_eq!(g.diplomatic_visibility(0, 1), levels, "{leader:?}");
        assert_eq!(g.diplomatic_visibility(1, 0), 0.0, "{leader:?}");
    }
}

/// Live, the place came on the turn of Castles in five of five games, the Spy
/// too in the two that had none yet, and the first Spy of all five had a
/// promotion to choose on its first turn.
#[cfg(any())]
fn castles_bring_catherine_a_spy_with_a_promotion_to_choose() {
    for (leader, spies) in [
        ("LEADER_CATHERINE_DE_MEDICI", 1),
        ("LEADER_ELEANOR_FRANCE", 0),
    ] {
        let (mut g, capital) = board("France", Some(leader));
        g.grant_free_technology(0, crate::name!("castles"));
        assert_eq!(g.spy_capacity(0), spies, "{leader}");
        assert_eq!(g.spy_agents(0) as i64, spies, "{leader}");
        for (id, spy) in &g.spies {
            assert_eq!(spy.city, Some(capital));
            assert_eq!(g.available_spy_promotions(*id).len(), 3);
        }
    }
}

#[cfg(any())]
fn a_suguba_makes_districts_cheaper_too() {
    let (mut g, capital) = board("Mali", None);
    g.turn = 10;
    g.players[0].techs.insert(crate::name!("writing"));
    // Room for a second district beside the Suguba.
    g.cities.get_mut(&capital).unwrap().pop = 10;
    for (governor, promotion) in [("reyna", "contractor"), ("moksha", "divine_architect")] {
        let state = GovernorState {
            city: Some(capital),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: [promotion.to_string()].into(),
        };
        g.players[0]
            .governor_roster
            .insert(governor.to_string(), state);
    }
    g.sync_governor_cities(0);
    let campus_prices = |g: &Game| {
        let items = g.producible_items(0, capital);
        let campus = |item: &Item| match item {
            Item::District { district, pos } if *district == "campus" => Some(*pos),
            _ => None,
        };
        let pos = items.iter().find_map(campus).expect("a Campus site");
        ["gold", "faith"].map(|currency| {
            let buy = Action::BuyDistrict {
                city: capital,
                district: crate::name!("campus"),
                pos,
                currency: currency.to_string(),
            };
            g.purchase_quote(0, &buy).expect("a Governor sells it")
        })
    };
    let before = campus_prices(&g);
    give_district(&mut g, capital, "suguba", 0);
    for (before, after) in before.into_iter().zip(campus_prices(&g)) {
        // Every price ends on a multiple of 5.
        assert!((after - before * 0.8).abs() < 5.0, "{before} {after}");
        assert!(after < before);
    }
}

/// `BuildOnFrontier` and `BuildInLine`.
#[cfg(any())]
fn the_great_wall_runs_in_a_line_along_the_border() {
    let (mut g, capital) = board("China", None);
    g.players[0].techs.insert(crate::name!("masonry"));
    let center = g.cities[&capital].pos;
    let own = |g: &mut Game, pos: Pos| {
        g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(capital);
        let tiles = &mut g.cities.get_mut(&capital).unwrap().owned_tiles;
        if !tiles.contains(&pos) {
            tiles.push(pos);
        }
    };
    for pos in g.wdisk(center, 2) {
        own(&mut g, pos);
    }
    let offered = |g: &Game, pos: Pos| {
        g.valid_improvements(0, pos)
            .iter()
            .any(|name| name == "great_wall")
    };
    let wall = |g: &mut Game, pos: Pos| {
        g.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("great_wall"));
    };
    let inner = g.nbrs(center)[0];
    assert!(!offered(&g, inner), "an inner tile is no frontier");

    // Three tiles of the outer ring in a row, and one outside it that touches
    // the first two.
    let ring = g.wring(center, 2);
    let first = ring[0];
    let second = *ring.iter().find(|pos| g.wdist(**pos, first) == 1).unwrap();
    let third = *ring
        .iter()
        .find(|pos| g.wdist(**pos, second) == 1 && g.wdist(**pos, first) == 2)
        .unwrap();
    let corner = g
        .nbrs(first)
        .into_iter()
        .find(|pos| g.wdist(*pos, second) == 1 && g.wdist(*pos, center) == 3)
        .unwrap();
    own(&mut g, corner);
    assert!(offered(&g, first));
    wall(&mut g, first);
    assert!(offered(&g, second) && offered(&g, corner));
    wall(&mut g, second);
    assert!(offered(&g, third), "the line goes on");
    assert!(!offered(&g, corner), "three in a triangle are no line");
    wall(&mut g, third);
    let branch = g
        .nbrs(second)
        .into_iter()
        .find(|pos| g.wdist(*pos, center) == 3 && g.wdist(*pos, first) == 2)
        .unwrap();
    own(&mut g, branch);
    assert!(!offered(&g, branch), "the second segment has its two");
}

/// A player's view keeps each city's Loyalty rate until something it is made
/// of changes.
#[cfg(any())]
fn a_kept_loyalty_rate_follows_lincolns_zones_and_a_loyal_colony() {
    let kept_is_fresh = |g: &Game, cid: u32| {
        let view = g.player_decision_view(0);
        let kept = view.city_loyalty_per_turn(&view.cities[&cid]);
        assert_eq!(kept, g.city_loyalty_per_turn(&g.cities[&cid]));
        kept
    };
    let (mut america, capital) = board("America", None);
    let before = kept_is_fresh(&america, capital);
    give_district(&mut america, capital, "industrial_zone", 0);
    assert!(kept_is_fresh(&america, capital) > before);

    let (mut phoenicia, _) = board("Phoenicia", None);
    let site = (20, 12);
    let shore = phoenicia.nbrs(site)[0];
    phoenicia.map.tiles.get_mut(&shore).unwrap().terrain = crate::name!("coast");
    let colony = phoenicia.place_city(0, site, None);
    for loyalty in [80.0, 95.0, 100.0] {
        phoenicia.cities.get_mut(&colony).unwrap().loyalty = loyalty;
        assert_eq!(kept_is_fresh(&phoenicia, colony), 100.0 - loyalty);
    }
}

/// Seat 0 as `civ`, with a Settler and no city.
fn at_sea(civ: &str) -> (Game, u32) {
    let (mut g, home) = board(civ, None);
    g.cities.remove(&home);
    let settler = g.place_new_unit("settler", 0, (18, 12)).unwrap();
    g.units.get_mut(&settler).unwrap().moves_left = 2.0;
    (g, settler)
}

#[cfg(any())]
fn kupe_learns_until_he_lands_and_lands_with_two_citizens_and_a_builder() {
    let landed = |civ: &str| {
        let (mut g, settler) = at_sea(civ);
        let voyage = g.player_policy_yields(0);
        g.current = 0;
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let city = g.player_city_ids(0)[0];
        let builders = |g: &Game| {
            g.units
                .values()
                .filter(|unit| unit.owner == 0 && unit.kind == crate::name!("builder"))
                .count()
        };
        let after = g.player_policy_yields(0);
        assert_eq!((after.science, after.culture), (0.0, 0.0));
        let first = (g.cities[&city].pop, builders(&g));
        // The second city is like anybody's.
        let settler = g.place_new_unit("settler", 0, (18, 18)).unwrap();
        g.units.get_mut(&settler).unwrap().moves_left = 2.0;
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let second = *g.player_city_ids(0).last().unwrap();
        assert_ne!(second, city);
        assert_eq!((g.cities[&second].pop, builders(&g)), (1, first.1));
        (voyage.science, voyage.culture, first.0, first.1)
    };
    assert_eq!(landed("Maori"), (2.0, 2.0, 2, 1));
    assert_eq!(landed("Rome"), (0.0, 0.0, 1, 0));
}

/// `civvis-t12-20261221T033302Z`: Poundmaker saw 40 of Curtin's 132 known tiles
/// on the turn before their Military Alliance, all of them on each of its twenty
/// turns, and 13 of 178 once it was over. With it came 136 tiles Curtin had
/// explored. It works both ways: as Poundmaker's ally we went from none of his 179
/// tiles to all 180 (`civvis-20261223T050729Z-cont1`).
#[cfg(any())]
fn poundmaker_and_his_allies_see_and_know_what_the_other_does() {
    let sees = |ours: &str, theirs: &str, ends: u32| {
        let (mut g, _) = board(ours, None);
        g.players[1].civ = theirs.to_string();
        for (one, other) in [(0, 1), (1, 0)] {
            g.players[one].alliances.insert(
                other,
                AllianceState {
                    kind: "research".to_string(),
                    points: 0.0,
                    level: 1,
                    ends: g.turn + ends,
                },
            );
        }
        let (their_city, far) = ((30, 12), (45, 20));
        g.players[0].explored.remove(&their_city);
        g.players[1].explored.insert(far);
        let in_sight = g.player_visibility(0).contains(&their_city);
        let shown = crate::obs::visibility(&g, 0).1.contains(&far);
        g.process_diplomacy(0);
        let knows = g.players[0].explored.contains(&far);
        assert_eq!(shown, knows, "the page and the player agree");
        (in_sight, knows)
    };
    assert_eq!(sees("Cree", "Egypt", 30), (true, true));
    assert_eq!(sees("Egypt", "Cree", 30), (true, true));
    assert_eq!(sees("Cree", "Egypt", 0), (false, false), "it has ended");
    assert_eq!(sees("Rome", "Egypt", 30), (false, false), "a first level");
}

/// All 22 logged games of this Qin had the Canal in a city's list before Steam
/// Power, 13 of them on the very turn of Masonry; his other persona never did.
#[cfg(any())]
fn qin_digs_canals_with_masonry() {
    let digs = |civ: &str, leader: Option<&str>, tech: &str| {
        let (mut g, _) = board(civ, leader);
        g.players[0].techs.clear();
        g.players[0].techs.insert(Name::new(tech));
        let canal = crate::name!("canal");
        assert!(!g.digs_early(0, crate::name!("aqueduct")));
        g.digs_early(0, canal)
    };
    assert!(digs("China", None, "masonry"));
    assert!(digs("China", Some("LEADER_QIN"), "masonry"));
    assert!(!digs("China", None, "mining"));
    assert!(!digs("China", Some("LEADER_QIN_ALT"), "masonry"));
    assert!(!digs("Rome", None, "masonry"));
}

#[cfg(any())]
fn bbg_moves_chinas_wonder_boosts_to_the_first_emperor_and_pays_him_food_per_wonder() {
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        for leader in [
            "LEADER_QIN",
            "LEADER_QIN_ALT",
            "LEADER_KUBLAI_KHAN_CHINA",
            "LEADER_WU_ZETIAN",
            "LEADER_YONGLE",
        ] {
            let (mut g, id) = board_in("China", Some(leader), rules);
            g.players[0].boosted_techs.clear();
            g.players[0].boosted_civics.clear();
            g.wonder_teaches_china(0, "pyramids");
            let emperor = leader == "LEADER_QIN";
            let boost = usize::from(emperor || !rules.uses_bbg());
            assert_eq!(g.players[0].boosted_techs.len(), boost, "{leader}");
            assert_eq!(g.players[0].boosted_civics.len(), boost, "{leader}");
            let food = |g: &Game| {
                g.city_yields_from_districts_to_palace(id, Yields::default())
                    .food
            };
            let before = food(&g);
            for (slot, wonder) in [crate::name!("oracle"), crate::name!("pyramids")]
                .into_iter()
                .enumerate()
            {
                let pos = g.nbrs(g.cities[&id].pos)[slot];
                g.map.tiles.get_mut(&pos).unwrap().wonder = Some(wonder);
                g.cities.get_mut(&id).unwrap().wonders.insert(wonder, pos);
            }
            assert_eq!(
                food(&g) - before,
                if emperor && rules.uses_bbg() {
                    2.0
                } else {
                    0.0
                },
                "{leader}"
            );
        }
    }
}

#[cfg(any())]
fn the_wall_pays_per_neighbor_and_qins_special_reward_only_once() {
    for (rules, leader, each, extra) in [
        (BaseRuleset::Civ6, "LEADER_QIN", 2.0, 0.0),
        (BaseRuleset::Bbg, "LEADER_QIN", 1.0, 1.0),
        (BaseRuleset::CplPractice, "LEADER_QIN", 1.0, 1.0),
        (BaseRuleset::CplPractice, "LEADER_QIN_ALT", 1.0, 0.0),
        (BaseRuleset::CplPractice, "LEADER_YONGLE", 1.0, 0.0),
    ] {
        let (mut g, id) = board_in("China", Some(leader), rules);
        let pos = (10, 14);
        let neighbors = g.nbrs(pos);
        let wall = |g: &mut Game, at: Pos| {
            let tile = g.map.tiles.get_mut(&at).unwrap();
            tile.owner_city = Some(id);
            tile.improvement = Some(crate::name!("great_wall"));
        };
        wall(&mut g, pos);
        g.players[0].techs.insert(crate::name!("masonry"));
        let alone = g.workable_tile_yields(pos);
        assert_eq!(alone.faith, 0.0);
        assert_eq!(alone.gold, if rules.uses_bbg() { 0.0 } else { 2.0 });
        wall(&mut g, neighbors[0]);
        let one = g.workable_tile_yields(pos);
        assert_eq!(one.gold - alone.gold, each + extra, "{leader}");
        assert_eq!(one.faith, extra, "{leader}");
        assert_eq!(one.culture, 0.0);
        g.players[0].techs.insert(crate::name!("castles"));
        wall(&mut g, neighbors[3]);
        let two = g.workable_tile_yields(pos);
        assert_eq!(two.gold - one.gold, each, "{leader}");
        assert_eq!(two.faith, extra, "{leader}");
        assert_eq!(two.culture, 2.0 * each, "{leader}");
        g.map.tiles.get_mut(&neighbors[0]).unwrap().pillaged = true;
        assert_eq!(g.workable_tile_yields(pos).culture, each);
    }
}
