use super::*;

/// Two seats on flat grass of one continent, a city each: seat 0's at (10, 12)
/// and seat 1's at (30, 12). Nobody has a unit.
fn board(civ: &str, leader: Option<&str>) -> (Game, u32) {
    let mut g = Game::new_full(2, 60, 24, 77_310, 200, 0, false);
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

#[test]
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

#[test]
fn phoenicia_starts_with_the_eureka_of_writing() {
    let knows = |civ: &str| {
        let (g, _) = board(civ, None);
        let writing = crate::name!("writing");
        g.players[0].boosted_techs.contains(&writing)
    };
    assert!(knows("Phoenicia"));
    assert!(!knows("Rome"));
}

#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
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
        (g.industrial_zone_loyalty(0, &g.cities[&capital]), raised)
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

/// Builders standing in or beside the city at `pos`.
fn builders_at(g: &Game, pos: Pos) -> usize {
    g.units
        .values()
        .filter(|unit| unit.kind == "builder" && g.wdist(unit.pos, pos) <= 1)
        .count()
}

#[test]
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

#[test]
fn romes_new_cities_have_a_road_to_the_capital() {
    for (civ, road) in [("Rome", true), ("Egypt", false)] {
        let (mut g, _) = board(civ, None);
        let near = g.place_city(0, (15, 12), None);
        g.new_city_gifts(0, near);
        for x in 11..15 {
            assert_eq!(g.map.tiles[&(x, 12)].road > 0, road, "{civ} at {x}");
        }
        // Sixteen tiles away is beyond a Trade Route.
        let beyond = g.place_city(0, (26, 12), None);
        g.new_city_gifts(0, beyond);
        assert_eq!(g.map.tiles[&(20, 12)].road, 0, "{civ}");
    }
}

#[test]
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
