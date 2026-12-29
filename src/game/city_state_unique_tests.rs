use super::*;
use crate::ai::{AdvancedAi, BasicAi, GrandStrategy};
use crate::name::Name;
use crate::setup::GameSpeed;

mod league_buildings;

pub(super) fn game_with_capitals(players: usize, seed: u64) -> (Game, Vec<u32>) {
    let mut game = Game::new_full(players, 28, 18, seed, 300, 0, false);
    let mut cities = Vec::new();
    for pid in 0..players {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        let city = game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
        cities.push(city);
    }
    (game, cities)
}

pub(super) fn add_city_state(game: &mut Game, name: &str) -> usize {
    let id = game.players.len();
    game.players.push(Player::new(id, name, true));
    id
}

pub(super) fn make_suzerain(game: &mut Game, leader: usize, minor: usize) {
    match game.players[leader]
        .envoys
        .iter_mut()
        .find(|(city_state, _)| *city_state == minor)
    {
        Some((_, count)) => *count = 3,
        None => game.players[leader].envoys.push((minor, 3)),
    }
}

fn install_alliance(game: &mut Game, first: usize, second: usize, kind: &str, level: i32) {
    let alliance = AllianceState {
        kind: kind.to_string(),
        points: match level {
            3.. => 240.0,
            2 => 80.0,
            _ => 0.0,
        },
        level,
        ends: game.turn + 60,
    };
    game.players[first]
        .alliances
        .insert(second, alliance.clone());
    game.players[second].alliances.insert(first, alliance);
}

pub(super) fn install_district(game: &mut Game, city_id: u32, district: &str) -> Pos {
    let center = game.cities[&city_id].pos;
    let position = game.cities[&city_id]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            *position != center
                && game.map.tiles[position].district.is_none()
                && game.map.tiles[position].wonder.is_none()
        })
        .unwrap();
    let tile = game.map.tiles.get_mut(&position).unwrap();
    tile.feature = None;
    tile.resource = None;
    tile.improvement = None;
    tile.district = Some(Name::new(district));
    tile.pillaged = false;
    game.cities
        .get_mut(&city_id)
        .unwrap()
        .districts
        .insert(Name::new(district), position);
    position
}

pub(super) fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}

#[cfg(any())]
fn gathering_storm_district_production_rows_apply_to_every_owner() {
    let (mut game, cities) = game_with_capitals(1, 89_094);
    let city = cities[0];
    let pos = owned_non_center_site(&game, city);
    let district = |family: &str| Item::District {
        district: Name::new(family),
        pos,
    };

    // MINOR_CIV_PRODUCTION_HARBORS applies to every type, and each of the
    // six type traits pays the matching specialty-district row.
    for (city_state, specialty) in [
        ("Geneva", "campus"),
        ("Mohenjo-Daro", "theater_square"),
        ("Yerevan", "holy_site"),
        ("Kabul", "encampment"),
        ("Auckland", "industrial_zone"),
        ("Zanzibar", "commercial_hub"),
    ] {
        game.players[0].is_minor = true;
        game.players[0].civ = city_state.to_string();
        assert_close(game.item_prod_mult(0, city, Some(&district("harbor"))), 6.0);
        assert_close(
            game.item_prod_mult(0, city, Some(&district(specialty))),
            6.0,
        );
        assert_close(game.item_prod_mult(0, city, Some(&district("dam"))), 1.0);
    }

    game.players[0].is_minor = false;
    game.players[0].civ = "Japan".to_string();
    for specialty in ["encampment", "holy_site", "theater_square"] {
        assert_close(
            game.item_prod_mult(0, city, Some(&district(specialty))),
            2.0,
        );
    }
    assert_close(game.item_prod_mult(0, city, Some(&district("campus"))), 1.0);

    game.players[0].civ = "Netherlands".to_string();
    assert_close(game.item_prod_mult(0, city, Some(&district("dam"))), 1.5);
    assert_close(game.item_prod_mult(0, city, Some(&district("campus"))), 1.0);

    // Veterans' two rows were already represented by the shared policy key;
    // keep that behavior pinned while adding the remaining eleven rows.
    game.players[0].civ = "Rome".to_string();
    game.players[0].policies.insert(crate::name!("veterancy"));
    for specialty in ["encampment", "harbor"] {
        assert_close(
            game.item_prod_mult(0, city, Some(&district(specialty))),
            1.3,
        );
    }
}

fn owned_non_center_site(game: &Game, city: u32) -> Pos {
    let center = game.cities[&city].pos;
    game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != center && game.map.tiles.contains_key(position))
        .expect("a founded capital owns a non-center tile")
}

fn prepare_improvement_site(game: &mut Game, position: Pos, terrain: &str, hills: bool) {
    let tile = game.map.tiles.get_mut(&position).unwrap();
    tile.terrain = Name::new(terrain);
    tile.hills = hills;
    tile.feature = None;
    tile.resource = None;
    tile.improvement = None;
    tile.pillaged = false;
    tile.flooded = false;
    tile.district = None;
    tile.district_foundation = None;
    tile.wonder = None;
}

#[cfg(any())]
fn rapa_nui_moai_are_suzerain_actions_with_real_adjacency_yields() {
    let (mut game, cities) = game_with_capitals(1, 89_101);
    let city = cities[0];
    let target = owned_non_center_site(&game, city);
    prepare_improvement_site(&mut game, target, "plains", false);
    for neighbor in game.nbrs(target) {
        if let Some(tile) = game.map.tiles.get_mut(&neighbor) {
            tile.feature = None;
        }
    }

    let rapa_nui = add_city_state(&mut game, "Rapa Nui");
    assert!(
        !game
            .valid_improvements(0, target)
            .contains(&crate::name!("moai")),
        "a normal civilization cannot place Rapa Nui's unique improvement"
    );
    make_suzerain(&mut game, 0, rapa_nui);
    assert!(game
        .valid_improvements(0, target)
        .contains(&crate::name!("moai")));

    let blocked_neighbor = game.nbrs(target)[0];
    game.map.tiles.get_mut(&blocked_neighbor).unwrap().feature = Some(crate::name!("forest"));
    assert!(
        !game
            .valid_improvements(0, target)
            .contains(&crate::name!("moai")),
        "Moai next to Woods must be refused"
    );
    game.map.tiles.get_mut(&blocked_neighbor).unwrap().feature = None;

    let builder = game.spawn_test_unit("builder", 0, target);
    let action = Action::Improve {
        unit: builder,
        improvement: crate::name!("moai"),
    };
    assert!(game.legal_actions(0).contains(&action));
    game.apply(0, &action).unwrap();

    let neighbor = game
        .nbrs(target)
        .into_iter()
        .find(|position| {
            game.cities[&city].owned_tiles.contains(position) && *position != game.cities[&city].pos
        })
        .expect("the capital ring contains adjacent owned sites");
    prepare_improvement_site(&mut game, neighbor, "plains", false);
    game.map.tiles.get_mut(&neighbor).unwrap().improvement = Some(crate::name!("moai"));
    let before = game.player_tile_yields(0, target, &game.map.tiles[&target]);
    game.players[0]
        .civics
        .insert(crate::name!("medieval_faires"));
    let after = game.player_tile_yields(0, target, &game.map.tiles[&target]);
    assert_close(after.culture, before.culture + 1.0);
}

#[cfg(any())]
fn portugal_nau_builds_feitorias_only_with_foreign_open_borders_and_pays_routes() {
    let (mut game, cities) = game_with_capitals(2, 89_102);
    let foreign_city = cities[1];
    let target = owned_non_center_site(&game, foreign_city);
    prepare_improvement_site(&mut game, target, "coast", false);
    let shore = game
        .nbrs(target)
        .into_iter()
        .find(|position| *position != game.cities[&foreign_city].pos)
        .expect("a map tile has a neighbouring shore site");
    prepare_improvement_site(&mut game, shore, "grassland", false);
    game.map.tiles.get_mut(&shore).unwrap().resource = Some(crate::name!("wheat"));
    game.players[0].civ = "Portugal".to_string();
    game.players[0].techs.insert(crate::name!("cartography"));
    game.players[1].civics.insert(crate::name!("early_empire"));

    assert!(
        !game
            .valid_improvements(0, target)
            .contains(&crate::name!("feitoria")),
        "foreign coast remains closed until its owner grants Open Borders"
    );
    game.players[1].open_borders_until.insert(0, game.turn + 30);
    assert!(game
        .valid_improvements(0, target)
        .contains(&crate::name!("feitoria")));

    let nau = game.spawn_test_unit("nau", 0, target);
    let action = Action::Improve {
        unit: nau,
        improvement: crate::name!("feitoria"),
    };
    assert!(game.legal_actions(0).contains(&action));
    let before = game.trade_route_yields(0, foreign_city);
    game.apply(0, &action).unwrap();
    let after = game.trade_route_yields(0, foreign_city);
    assert_close(after.gold, before.gold + 4.0);
    assert_close(after.production, before.production + 1.0);
}

#[cfg(any())]
fn special_improver_units_and_incan_mountain_roads_are_actionable() {
    let (mut game, cities) = game_with_capitals(1, 89_103);
    let city = cities[0];
    let center = game.cities[&city].pos;
    let sites: Vec<Pos> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != center)
        .take(3)
        .collect();
    assert_eq!(sites.len(), 3, "the capital needs three improvement sites");

    game.players[0].civ = "Maori".to_string();
    prepare_improvement_site(&mut game, sites[0], "plains", true);
    let toa = game.spawn_test_unit("toa", 0, sites[0]);
    let pa = Action::Improve {
        unit: toa,
        improvement: crate::name!("maori_pa"),
    };
    assert!(game.legal_actions(0).contains(&pa));
    game.apply(0, &pa).unwrap();
    assert_eq!(
        game.map.tiles[&sites[0]].improvement.as_deref(),
        Some("maori_pa")
    );

    game.players[0].civ = "Rome".to_string();
    prepare_improvement_site(&mut game, sites[1], "grassland", false);
    let legion = game.spawn_test_unit("legion", 0, sites[1]);
    let fort = Action::Improve {
        unit: legion,
        improvement: crate::name!("roman_fort"),
    };
    assert!(game.legal_actions(0).contains(&fort));
    game.apply(0, &fort).unwrap();
    assert_eq!(
        game.map.tiles[&sites[1]].improvement.as_deref(),
        Some("roman_fort")
    );

    game.players[0].civ = "Inca".to_string();
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    prepare_improvement_site(&mut game, sites[2], "mountain", false);
    let builder = game.spawn_test_unit("builder", 0, center);
    assert!(
        !game.can_enter(builder, center, sites[2]),
        "a Qhapaq Nan is built from beside its mountain"
    );
    let road = Action::ImproveBeside {
        unit: builder,
        improvement: crate::name!("qhapaq_nan"),
        pos: sites[2],
    };
    assert!(game.legal_actions(0).contains(&road));
    game.apply(0, &road).unwrap();
    assert_eq!(
        game.map.tiles[&sites[2]].improvement.as_deref(),
        Some("qhapaq_nan")
    );
}

#[cfg(any())]
fn basic_ai_spends_toa_and_legion_charges_on_their_unique_improvements() {
    let (mut game, cities) = game_with_capitals(1, 89_104);
    let city = cities[0];
    let sites: Vec<Pos> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != game.cities[&city].pos)
        .take(2)
        .collect();
    assert_eq!(sites.len(), 2, "the capital needs two usable sites");

    game.players[0].civ = "Maori".to_string();
    prepare_improvement_site(&mut game, sites[0], "plains", true);
    let toa = game.spawn_test_unit("toa", 0, sites[0]);
    assert_eq!(
        BasicAi::new().special_improver_step(&mut game, 0, toa),
        Some(true)
    );
    assert_eq!(
        game.map.tiles[&sites[0]].improvement.as_deref(),
        Some("maori_pa")
    );

    game.players[0].civ = "Rome".to_string();
    prepare_improvement_site(&mut game, sites[1], "grassland", false);
    let legion = game.spawn_test_unit("legion", 0, sites[1]);
    assert_eq!(
        BasicAi::new().special_improver_step(&mut game, 0, legion),
        Some(true)
    );
    assert_eq!(
        game.map.tiles[&sites[1]].improvement.as_deref(),
        Some("roman_fort")
    );
}

#[cfg(any())]
fn basic_ai_routes_a_charged_toa_to_its_only_legal_pa_site() {
    let (mut game, cities) = game_with_capitals(1, 89_108);
    let city = cities[0];
    let center = game.cities[&city].pos;
    let sites: Vec<Pos> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != center)
        .collect();
    let target = sites
        .iter()
        .copied()
        .find(|position| {
            game.nbrs(*position)
                .into_iter()
                .any(|neighbor| neighbor != center && sites.contains(&neighbor))
        })
        .expect("the capital ring contains adjacent non-center sites");
    let start = game
        .nbrs(target)
        .into_iter()
        .find(|position| *position != center && sites.contains(position))
        .expect("the Pa site has an adjacent owned approach");
    for position in &sites {
        prepare_improvement_site(&mut game, *position, "grassland", false);
    }
    prepare_improvement_site(&mut game, target, "plains", true);
    game.players[0].civ = "Maori".to_string();
    let toa = game.spawn_test_unit("toa", 0, start);

    assert_eq!(
        BasicAi::new().special_improver_step(&mut game, 0, toa),
        Some(true)
    );
    assert_eq!(game.units[&toa].pos, target);
    assert!(
        game.map.tiles[&target].improvement.is_none(),
        "the first action should route the Toa; a later action spends the charge"
    );
}

#[cfg(any())]
fn advanced_ai_spends_nau_charge_only_on_an_open_foreign_feitoria_site() {
    let (mut game, cities) = game_with_capitals(2, 89_105);
    let foreign_city = cities[1];
    let target = owned_non_center_site(&game, foreign_city);
    prepare_improvement_site(&mut game, target, "coast", false);
    let shore = game
        .nbrs(target)
        .into_iter()
        .find(|position| *position != game.cities[&foreign_city].pos)
        .expect("the foreign coast needs an adjacent land resource");
    prepare_improvement_site(&mut game, shore, "grassland", false);
    game.map.tiles.get_mut(&shore).unwrap().resource = Some(crate::name!("wheat"));
    game.players[0].civ = "Portugal".to_string();
    game.players[0].techs.insert(crate::name!("cartography"));
    game.players[1].civics.insert(crate::name!("early_empire"));
    let nau = game.spawn_test_unit("nau", 0, target);
    let mut ai = AdvancedAi::new();

    assert_eq!(
        ai.advanced_special_improver_step(&mut game, 0, nau, GrandStrategy::Diplomacy),
        None,
        "without Open Borders the Nau must keep its charge and fall back to military behavior"
    );
    assert!(game.map.tiles[&target].improvement.is_none());

    game.players[1].open_borders_until.insert(0, game.turn + 30);
    assert_eq!(
        ai.advanced_special_improver_step(&mut game, 0, nau, GrandStrategy::Diplomacy),
        Some(true)
    );
    assert_eq!(
        game.map.tiles[&target].improvement.as_deref(),
        Some("feitoria")
    );
}

#[cfg(any())]
fn advanced_ai_routes_a_nau_to_the_best_reachable_feitoria_site() {
    let seed = crate::rng::fixture_seed("NAUFEITORIAROUTE", 89_109);
    let (mut game, cities) = game_with_capitals(2, seed);
    let foreign_city = cities[1];
    let center = game.cities[&foreign_city].pos;
    let sites: Vec<Pos> = game.cities[&foreign_city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != center)
        .collect();
    let (target, start, shore) = sites
        .iter()
        .copied()
        .find_map(|target| {
            sites
                .iter()
                .copied()
                .filter(|start| game.nbrs(target).contains(start))
                .find_map(|start| {
                    game.nbrs(target)
                        .into_iter()
                        .find(|shore| {
                            *shore != center && *shore != start && !game.nbrs(start).contains(shore)
                        })
                        .map(|shore| (target, start, shore))
                })
        })
        .expect("the capital ring needs a coast, approach, and exclusive shore");
    for position in &sites {
        prepare_improvement_site(&mut game, *position, "grassland", false);
    }
    for position in game.nbrs(target) {
        prepare_improvement_site(&mut game, position, "grassland", false);
    }
    prepare_improvement_site(&mut game, target, "coast", false);
    prepare_improvement_site(&mut game, start, "coast", false);
    game.map.tiles.get_mut(&shore).unwrap().resource = Some(crate::name!("wheat"));
    game.players[0].civ = "Portugal".to_string();
    game.players[0].techs.insert(crate::name!("cartography"));
    game.players[1].civics.insert(crate::name!("early_empire"));
    game.players[1].open_borders_until.insert(0, game.turn + 30);
    let nau = game.spawn_test_unit("nau", 0, start);
    let mut ai = AdvancedAi::new();

    assert!(
        !game
            .valid_improvements(0, start)
            .contains(&crate::name!("feitoria")),
        "the approach is water but lacks the required adjacent resource"
    );
    assert!(game
        .valid_improvements(0, target)
        .contains(&crate::name!("feitoria")));
    assert_eq!(
        ai.advanced_special_improver_step(&mut game, 0, nau, GrandStrategy::Diplomacy),
        Some(true)
    );
    assert_eq!(game.units[&nau].pos, target);
    assert!(game.map.tiles[&target].improvement.is_none());
}

#[cfg(any())]
fn a_query_can_rule_out_absent_city_states_but_a_name_bit_never_grants_a_bonus() {
    let seed = crate::rng::fixture_seed("MINORNAMES", 89_001);
    let (mut game, _) = game_with_capitals(3, seed);
    // Same first byte and length as Geneva, with a real delegation.
    let other = add_city_state(&mut game, "Gxxxxx");
    make_suzerain(&mut game, 0, other);
    {
        let _memo = game.query_memo();
        assert!(!game.grants_city_state_unique_bonus(0, "Geneva"));
        assert!(!game.grants_city_state_unique_bonus(0, "Kabul"));
        assert!(game.memo.city_state_names.get().is_some());
    }
    assert_eq!(game.memo.city_state_names.get(), None);
    let kabul = add_city_state(&mut game, "Kabul");
    make_suzerain(&mut game, 1, kabul);
    install_alliance(&mut game, 0, 1, "economic", 3);
    let names: Vec<_> = game
        .rules
        .city_states
        .roster
        .iter()
        .map(|seat| seat.name.as_str())
        .chain(["Gxxxxx", "", "Québec"])
        .collect();
    let read = || {
        names
            .iter()
            .map(|name| game.grants_city_state_unique_bonus(0, name))
            .collect::<Vec<_>>()
    };
    let unguarded = read();
    assert!(unguarded.contains(&true));
    assert_eq!(game.memo.city_state_names.get(), None);
    {
        let _memo = game.query_memo();
        assert!(game.grants_city_state_unique_bonus(0, "Kabul"));
        {
            let _nested = game.query_memo();
            assert_eq!(read(), unguarded);
        }
        assert!(game.memo.city_state_names.get().is_some());
        assert_eq!(game.clone().memo.city_state_names.get(), None);
    }
    game.players[kabul].alive = false;
    let _memo = game.query_memo();
    assert!(!game.grants_city_state_unique_bonus(0, "Kabul"));
}

#[cfg(any())]
fn economic_level_three_shares_unique_suzerain_bonuses_without_relays() {
    let (mut game, _) = game_with_capitals(3, 89_001);
    let geneva = add_city_state(&mut game, "Geneva");
    make_suzerain(&mut game, 1, geneva);

    install_alliance(&mut game, 0, 1, "economic", 2);
    assert!(!game.grants_city_state_unique_bonus(0, "Geneva"));
    game.players[0].alliances.get_mut(&1).unwrap().level = 3;
    game.players[1].alliances.get_mut(&0).unwrap().level = 3;
    assert!(game.grants_city_state_unique_bonus(0, "Geneva"));
    assert!(game.grants_city_state_unique_bonus(1, "Geneva"));
    assert!(!game.grants_city_state_unique_bonus(2, "Geneva"));

    install_alliance(&mut game, 1, 2, "economic", 3);
    assert!(game.grants_city_state_unique_bonus(2, "Geneva"));
    game.players[0].alliances.clear();
    game.players[1].alliances.remove(&0);
    assert!(game.grants_city_state_unique_bonus(2, "Geneva"));
    assert!(!game.grants_city_state_unique_bonus(0, "Geneva"));

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert!(restored.grants_city_state_unique_bonus(2, "Geneva"));
}

#[cfg(any())]
fn city_state_trade_route_and_sovereignty_match_gathering_storm_host() {
    let (mut game, _) = game_with_capitals(2, 89_008);
    let scientific = add_city_state(&mut game, "Geneva");
    let position = game
        .map
        .tiles
        .iter()
        .find_map(|(position, tile)| {
            (tile.owner_city.is_none()
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile))
            .then_some(*position)
        })
        .expect("the map has room for a city-state route destination");
    let city = game.found_city_for(scientific, position, None);

    let ordinary = game.trade_route_yields(0, city);
    assert_close(ordinary.gold, 3.0);
    // The shipped city-state SEND_TRADE_ROUTE_BONUS rows wait for Sovereignty. This
    // destination has no district, so there is no other source of Science.
    assert_close(ordinary.science, 0.0);

    game.active_congress_effects.push(CongressEffect {
        resolution: "sovereignty".to_string(),
        outcome: "A".to_string(),
        target: "scientific".to_string(),
        expires: game.turn + 1,
    });
    let sovereign = game.trade_route_yields(0, city);
    assert_close(sovereign.gold, ordinary.gold);
    assert_close(sovereign.science, 2.0);
    for (kind, paid) in [("cultural", 0.0), ("scientific", 2.0)] {
        game.active_congress_effects[0].target = kind.into();
        assert_close(game.trade_route_yields(0, city).science, paid);
    }

    let suzerain = add_city_state(&mut game, "Hattusa");
    make_suzerain(&mut game, 0, suzerain);
    assert!(game.grants_city_state_unique_bonus(0, "Hattusa"));
    game.active_congress_effects.clear();
    game.active_congress_effects.push(CongressEffect {
        resolution: "sovereignty".to_string(),
        outcome: "B".to_string(),
        target: "scientific".to_string(),
        expires: game.turn + 1,
    });
    assert!(
        !game.grants_city_state_unique_bonus(0, "Hattusa"),
        "Sovereignty B disables a matching type's unique Suzerain bonus"
    );
}

#[cfg(any())]
fn carthage_mohenjo_daro_and_auckland_modify_their_native_systems() {
    let (mut game, cities) = game_with_capitals(2, 89_002);
    let city = cities[0];
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    let encampment = install_district(&mut game, city, "encampment");
    let carthage = add_city_state(&mut game, "Carthage");
    let base_capacity = game.trade_capacity(0);
    make_suzerain(&mut game, 0, carthage);
    assert_eq!(game.trade_capacity(0), base_capacity + 1);
    assert_eq!(game.cs_type("Carthage"), "militaristic");

    let center = game.cities[&city].pos;
    game.map.tiles.get_mut(&center).unwrap().river_edges = [false; 6];
    for neighbor in game.nbrs(center) {
        let tile = game.map.tiles.get_mut(&neighbor).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.river_edges = [false; 6];
    }
    let housing_without = game.city_housing(&game.cities[&city]);
    game.players[carthage].civ = "Mohenjo-Daro".to_string();
    assert_close(
        game.city_housing(&game.cities[&city]),
        housing_without + 3.0,
    );
    // A live board's own answer for the plot does not take the bonus away.
    Arc::make_mut(&mut game.observed_fresh_water).insert(center, false);
    assert_close(
        game.city_housing(&game.cities[&city]),
        housing_without + 3.0,
    );
    let index = game.map.tiles.index_of(center).unwrap();
    assert!(game.city_site_water_indexed(center, index, true).0);
    assert!(!game.city_site_water_indexed(center, index, false).0);

    let water = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != center && *position != encampment)
        .unwrap();
    {
        let tile = game.map.tiles.get_mut(&water).unwrap();
        tile.terrain = crate::name!("coast");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
    }
    let baseline = game.player_tile_yields(0, water, &game.map.tiles[&water]);
    game.players[carthage].civ = "Auckland".to_string();
    let ancient = game.player_tile_yields(0, water, &game.map.tiles[&water]);
    assert_close(ancient.production, baseline.production + 1.0);
    // `REQUIREMENT_PLAYER_ERA_AT_LEAST`: the world moving on is not enough.
    game.world_era = 4;
    let world_only = game.player_tile_yields(0, water, &game.map.tiles[&water]);
    assert_close(world_only.production, baseline.production + 1.0);
    let industrial_tech = game
        .rules
        .techs
        .iter()
        .find(|(_, spec)| spec.era == 4)
        .map(|(name, _)| *name)
        .expect("the tree has an Industrial technology");
    game.players[0].techs.insert(industrial_tech);
    let industrial = game.player_tile_yields(0, water, &game.map.tiles[&water]);
    assert_close(industrial.production, baseline.production + 2.0);
}

#[cfg(any())]
fn geneva_kabul_and_yerevan_apply_yields_experience_and_promotion_choice() {
    let (mut game, cities) = game_with_capitals(2, 89_003);
    let minor = add_city_state(&mut game, "Hattusa");
    make_suzerain(&mut game, 0, minor);
    let science_without = game.city_yields(cities[0]).science;
    game.players[minor].civ = "Geneva".to_string();
    assert_close(game.city_yields(cities[0]).science, science_without * 1.15);
    game.at_war.insert(pair(0, 1));
    assert_close(game.city_yields(cities[0]).science, science_without);
    game.at_war.clear();
    // `PLAYER_IS_AT_PEACE_WITH_ALL_MAJORS`: a city-state's war is no matter.
    let other = add_city_state(&mut game, "Hattusa");
    game.at_war.insert(pair(0, other));
    assert_close(game.city_yields(cities[0]).science, science_without * 1.15);
    game.at_war.clear();

    game.players[minor].civ = "Carthage".to_string();
    let attacker = game.spawn_test_unit("warrior", 0, game.cities[&cities[0]].pos);
    let defender = game.spawn_test_unit("warrior", 1, game.cities[&cities[1]].pos);
    let opponent = game.units[&defender].clone();
    game.award_unit_combat_xp(attacker, &opponent, false, true, false);
    assert_eq!(game.units[&attacker].xp, 4);
    game.units.get_mut(&attacker).unwrap().xp = 0;
    game.players[minor].civ = "Kabul".to_string();
    game.award_unit_combat_xp(attacker, &opponent, false, true, false);
    assert_eq!(game.units[&attacker].xp, 8);
    game.units.get_mut(&attacker).unwrap().xp = 0;
    game.award_initiated_combat_xp(attacker, 1, 3.0);
    assert_eq!(
        game.units[&attacker].xp, 6,
        "Kabul also doubles fixed XP from initiated district combat"
    );
    // It adds to what else the unit has: 3 with +50% and +100% is 7.5.
    let unit = game.units.get_mut(&attacker).unwrap();
    (unit.xp, unit.xp_bonus_pct) = (0, 50.0);
    game.award_initiated_combat_xp(attacker, 1, 3.0);
    assert_eq!(game.units[&attacker].xp, 8);
    game.units.get_mut(&attacker).unwrap().xp_bonus_pct = 0.0;

    game.players[minor].civ = "Kandy".to_string();
    let apostle = game.spawn_test_unit("apostle", 0, game.cities[&cities[0]].pos);
    assert_eq!(game.available_promotions(apostle).len(), 3);
    game.players[minor].civ = "Yerevan".to_string();
    assert_eq!(game.available_promotions(apostle).len(), 9);
}

#[cfg(any())]
fn hattusa_stockholm_and_vilnius_use_resources_gpp_and_real_adjacency() {
    let (mut game, cities) = game_with_capitals(2, 89_004);
    let city = cities[0];
    let minor = add_city_state(&mut game, "Geneva");
    make_suzerain(&mut game, 0, minor);
    game.players[0].techs.insert(crate::name!("bronze_working"));
    for position in game.cities[&city].owned_tiles.clone() {
        game.map.tiles.get_mut(&position).unwrap().resource = None;
    }
    assert_close(game.strategic_resource_rate(0, "iron"), 0.0);
    game.players[minor].civ = "Hattusa".to_string();
    assert_close(game.strategic_resource_rate(0, "iron"), 2.0);

    let campus = install_district(&mut game, city, "campus");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    let mut without_stockholm = game.clone();
    without_stockholm.players[minor].civ = "Geneva".to_string();
    without_stockholm.process_great_people(0);
    game.players[minor].civ = "Stockholm".to_string();
    game.process_great_people(0);
    assert_close(
        game.players[0].gpp["scientist"],
        without_stockholm.players[0].gpp["scientist"] + 1.0,
    );

    let theater = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| {
            *position != game.cities[&city].pos
                && *position != campus
                && game.map.tiles[position].district.is_none()
        })
        .unwrap();
    game.map.tiles.get_mut(&theater).unwrap().district = Some(crate::name!("theater_square"));
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("theater_square"), theater);
    let wonder = game
        .nbrs(theater)
        .into_iter()
        .find(|position| *position != game.cities[&city].pos && *position != campus)
        .unwrap();
    game.map.tiles.get_mut(&wonder).unwrap().wonder = Some(crate::name!("pyramids"));
    install_alliance(&mut game, 0, 1, "research", 2);
    game.players[minor].civ = "Mohenjo-Daro".to_string();
    let ordinary = game
        .district_yields(crate::name!("theater_square"), theater)
        .culture;
    assert!(ordinary > 0.0);
    game.players[minor].civ = "Vilnius".to_string();
    assert_close(
        game.district_yields(crate::name!("theater_square"), theater)
            .culture,
        ordinary * 2.0,
    );

    // The host pays a district whole numbers: 1 stays 1 under an Alliance of
    // level 1 (57 of 57 logged readings), and is 2 with a card that doubles it
    // (89 of 90), not 1.5 and 2.5. From 2 it pays 3.
    let culture = |game: &Game| {
        game.district_yields(crate::name!("theater_square"), theater)
            .culture
    };
    let near: Vec<Pos> = game
        .nbrs(theater)
        .into_iter()
        .filter(|position| *position != game.cities[&city].pos && *position != campus)
        .collect();
    game.players[0].alliances.clear();
    for &position in &near {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        (tile.wonder, tile.district) = (None, None);
    }
    for &position in &near {
        game.board_written();
        if culture(&game) == 1.0 {
            break;
        }
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.district = Some(crate::name!("campus"));
    }
    assert_close(culture(&game), 1.0);
    install_alliance(&mut game, 0, 1, "research", 1);
    game.board_written();
    assert_close(culture(&game), 1.0);
    game.players[0].policies.insert(crate::name!("aesthetics"));
    game.board_written();
    assert_close(culture(&game), 2.0);
}

#[cfg(any())]
fn zanzibar_and_kandy_supply_luxuries_relics_and_relic_faith() {
    let (mut game, cities) = game_with_capitals(1, 89_005);
    let city = cities[0];
    let minor = add_city_state(&mut game, "Zanzibar");
    let luxuries_without = game.empire_luxuries(0);
    let amenities_without = game.city_amenity_surplus(&game.cities[&city]);
    make_suzerain(&mut game, 0, minor);
    assert_eq!(game.empire_luxuries(0), luxuries_without + 2);
    assert_eq!(
        game.city_amenity_surplus(&game.cities[&city]),
        amenities_without + 2
    );

    game.players[minor].civ = "Yerevan".to_string();
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("temple"));
    game.players[0]
        .counters
        .insert("great_work:relic".to_string(), 1);
    let faith_without = game.city_yields(city).faith;
    game.players[minor].civ = "Kandy".to_string();
    let multiplier = game.amenity_yield_mult(&game.cities[&city]);
    assert_close(
        game.city_yields(city).faith,
        faith_without + 2.0 * multiplier,
    );

    let natural_wonder = game
        .map
        .tiles
        .iter()
        .find_map(|(position, tile)| {
            tile.feature.as_ref().and_then(|feature| {
                game.rules.features[feature]
                    .natural_wonder
                    .then_some((*position, *feature))
            })
        })
        .unwrap();
    game.players[0].explored.remove(&natural_wonder.0);
    game.players[0]
        .discovered_natural_wonders
        .remove(&natural_wonder.1);
    let relics_before = game.players[0].counters["great_work:relic"];
    game.reveal(0, natural_wonder.0, 0);
    assert_eq!(
        game.players[0].counters["great_work:relic"],
        relics_before + 1
    );
}

#[cfg(any())]
fn zanzibar_luxuries_each_supply_six_cities() {
    let (mut game, _) = game_with_capitals(1, 89_012);
    while game.player_city_ids(0).len() < 7 {
        let existing: Vec<Pos> = game
            .player_city_ids(0)
            .into_iter()
            .map(|city| game.cities[&city].pos)
            .collect();
        let position = game
            .map
            .tiles
            .iter()
            .find_map(|(position, tile)| {
                (tile.owner_city.is_none()
                    && game.rules.is_passable(tile)
                    && !game.rules.is_water(tile)
                    && existing
                        .iter()
                        .all(|city| game.wdist(*city, *position) >= 3))
                .then_some(*position)
            })
            .expect("map has room for the Zanzibar allocation test");
        game.found_city_for(0, position, None);
    }
    let before: i64 = game.luxury_amenity_allocations_uncached(0).values().sum();
    let zanzibar = add_city_state(&mut game, "Zanzibar");
    make_suzerain(&mut game, 0, zanzibar);
    let after: i64 = game.luxury_amenity_allocations_uncached(0).values().sum();
    assert_eq!(
        after - before,
        12,
        "Cinnamon and Cloves provide six Amenities each"
    );
}

#[cfg(any())]
fn suzerains_improve_repair_and_accumulate_city_state_resources() {
    let (mut game, _) = game_with_capitals(1, 89_013);
    let minor = add_city_state(&mut game, "Geneva");
    let position = game
        .map
        .tiles
        .iter()
        .find_map(|(position, tile)| {
            (tile.owner_city.is_none()
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile))
            .then_some(*position)
        })
        .unwrap();
    let city = game.found_city_for(minor, position, None);
    let resource = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|tile| *tile != position)
        .unwrap();
    {
        let tile = game.map.tiles.get_mut(&resource).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = Some(crate::name!("iron"));
        tile.improvement = None;
        tile.pillaged = false;
    }
    game.players[0]
        .techs
        .extend(["mining", "bronze_working"].into_iter().map(Name::new));
    let builder = game.spawn_test_unit("builder", 0, resource);

    assert!(!game
        .valid_improvements(0, resource)
        .contains(&crate::name!("mine")));
    make_suzerain(&mut game, 0, minor);
    assert!(game
        .valid_improvements(0, resource)
        .contains(&crate::name!("mine")));
    game.apply(
        0,
        &Action::Improve {
            unit: builder,
            improvement: crate::name!("mine"),
        },
    )
    .unwrap();
    assert_close(game.strategic_resource_rate(0, "iron"), 2.0);
    assert_eq!(game.players[0].improved_abroad, vec![resource]);

    game.map.tiles.get_mut(&resource).unwrap().pillaged = true;
    game.units.get_mut(&builder).unwrap().moves_left = 2.0;
    let repair = Action::RepairImprovement { unit: builder };
    assert!(game.legal_actions(0).contains(&repair));
    game.apply(0, &repair).unwrap();
    assert!(!game.map.tiles[&resource].pillaged);
}

#[cfg(any())]
fn every_shipped_city_state_has_its_shipped_type() {
    // Civilization VI's own forty-eight city-states and the
    // `MinorCivBonuses` type each one pays its 1/3/6 Envoy thresholds in,
    // read out of the shipped `Leaders_XP2.MinorCivBonusType` rows. Eight per
    // type, which is the balance the real roster ships.
    let expected = [
        ("Kabul", "militaristic"),
        ("Geneva", "scientific"),
        ("Hattusa", "scientific"),
        ("Mohenjo-Daro", "cultural"),
        ("Yerevan", "religious"),
        ("Zanzibar", "trade"),
        ("Auckland", "industrial"),
        ("Valletta", "militaristic"),
        ("Vilnius", "cultural"),
        ("Kandy", "religious"),
        ("Jerusalem", "religious"),
        ("Brussels", "industrial"),
        ("Preslav", "militaristic"),
        ("Antananarivo", "cultural"),
        ("Mogadishu", "trade"),
        ("Cahokia", "trade"),
        ("Akkad", "militaristic"),
        ("Anshan", "scientific"),
        ("Armagh", "religious"),
        ("Ayutthaya", "cultural"),
        ("Bandar Brunei", "trade"),
        ("Bologna", "scientific"),
        ("Buenos Aires", "industrial"),
        ("Caguana", "cultural"),
        ("Cardiff", "industrial"),
        ("Chinguetti", "religious"),
        ("Fez", "scientific"),
        ("Granada", "militaristic"),
        ("Hong Kong", "industrial"),
        ("Hunza", "trade"),
        ("Johannesburg", "industrial"),
        ("Kumasi", "cultural"),
        ("La Venta", "religious"),
        ("Lahore", "militaristic"),
        ("Mexico City", "industrial"),
        ("Mitla", "scientific"),
        ("Muscat", "trade"),
        ("Nalanda", "scientific"),
        ("Nan Madol", "cultural"),
        ("Nazca", "religious"),
        ("Ngazargamu", "militaristic"),
        ("Rapa Nui", "cultural"),
        ("Samarkand", "trade"),
        ("Singapore", "industrial"),
        ("Taruga", "scientific"),
        ("Vatican City", "religious"),
        ("Venice", "trade"),
        ("Wolin", "militaristic"),
    ];
    let game = Game::new_full(2, 24, 16, 77_001, 300, 0, false);
    for (city_state, kind) in expected {
        assert_eq!(game.cs_type(city_state), kind, "{city_state}");
    }
    for kind in [
        "scientific",
        "cultural",
        "religious",
        "militaristic",
        "industrial",
        "trade",
    ] {
        assert_eq!(
            expected.iter().filter(|(_, have)| *have == kind).count(),
            8,
            "{kind}"
        );
    }
    assert_eq!(expected.len(), 48);
}

#[cfg(any())]
fn type_and_bonus_agree_with_a_roster_walk_for_every_name_and_for_misses() {
    let (game, _) = game_with_capitals(2, 14321);
    let roster = &game.rules.city_states.roster;
    assert!(!roster.is_empty());
    for name in roster
        .iter()
        .map(|s| s.name.as_str())
        .chain(["", "Unknown city-state", "kabul"])
    {
        let first = roster.iter().find(|s| s.name == name);
        assert_eq!(
            game.cs_type(name),
            first.map_or("trade", |s| s.kind.as_str()),
            "{name}"
        );
        assert_eq!(
            game.cs_bonus(name),
            first
                .filter(|s| s.implemented)
                .and_then(|s| s.bonus.as_deref()),
            "{name}"
        );
    }
}

#[cfg(any())]
fn a_replacement_roster_uses_its_first_matching_seat_even_if_the_bonus_is_disabled() {
    let (mut game, _) = game_with_capitals(2, 14322);
    let mut values = Rules::shipped_values();
    values.get_mut("city_states").unwrap()["roster"] = serde_json::json!([
        {"name":"São Luís","type":"industrial","bonus":"first","implemented":false},
        {"name":"São Luís","type":"scientific","bonus":"later","implemented":true},
        {"name":"Kabul","type":"religious","bonus":"replacement","implemented":true},
        {"name":"Modded","type":"additional","implemented":true}
    ]);
    game.rules = std::sync::Arc::new(Rules::from_values(values).unwrap());
    assert_eq!(game.cs_type("São Luís"), "industrial");
    assert_eq!(game.cs_bonus("São Luís"), None);
    assert_eq!(game.cs_type("Sao Luis"), "trade");
    assert_eq!(game.cs_type("Kabul"), "religious");
    assert_eq!(game.cs_bonus("Kabul"), Some("replacement"));
    assert_eq!(game.cs_type("Modded"), "additional");
    assert_eq!(game.cs_bonus("Modded"), None);
    assert_eq!(game.cs_type("Geneva"), "trade");
    assert_eq!(game.cs_bonus("Geneva"), None);
}

#[cfg(any())]
fn the_roster_seats_the_shipped_forty_eight_before_any_other_name() {
    // Seating order is what decides which city-states an ordinary game meets.
    // The shipped forty-eight come first, so only the largest maps ever reach
    // the extra identities.
    let rules = crate::rules::Rules::shipped();
    let roster = &rules.city_states.roster;
    let shipped = roster.iter().filter(|seat| seat.shipped).count();
    assert_eq!(shipped, 48);
    assert!(
        roster[..48].iter().all(|seat| seat.shipped),
        "a name the game never seats was placed inside the first forty-eight"
    );
    assert!(
        roster[48..].iter().all(|seat| !seat.shipped),
        "a shipped city-state was pushed past the first forty-eight"
    );
    // Identity is the name, and two seats sharing one would share a Suzerain
    // bonus.
    let mut names: Vec<&str> = roster.iter().map(|seat| seat.name.as_str()).collect();
    names.sort_unstable();
    let unique = names.len();
    names.dedup();
    assert_eq!(names.len(), unique, "two city-state seats share a name");
    // Every roster name must be a known identity, and every identity seatable.
    for seat in roster {
        assert!(
            crate::game::CITY_STATE_NAMES.contains(&seat.name.as_str()),
            "{} is not a city-state identity",
            seat.name
        );
    }
    assert_eq!(roster.len(), crate::game::CITY_STATE_NAMES.len());
}

#[cfg(any())]
fn no_city_state_seat_claims_a_suzerain_bonus_the_engine_does_not_have() {
    // `implemented` is what `cs_bonus` gates on. A seat that declares a bonus
    // it does not have would otherwise read as a working bonus that silently
    // does nothing.
    let rules = crate::rules::Rules::shipped();
    let game = Game::new_full(2, 24, 16, 77_002, 300, 0, false);
    for seat in &rules.city_states.roster {
        if seat.implemented {
            assert!(
                seat.bonus.is_some(),
                "{} is marked implemented with no bonus key",
                seat.name
            );
            assert_eq!(
                game.cs_bonus(&seat.name),
                seat.bonus.as_deref(),
                "{}",
                seat.name
            );
        } else {
            assert_eq!(game.cs_bonus(&seat.name), None, "{}", seat.name);
        }
    }
}

/// Valletta sells every building of the City Center and the Encampment for
/// Faith, the Walls at half price, and none of the Walls for Gold.
#[cfg(any())]
fn valletta_sells_city_center_and_encampment_buildings_and_the_walls() {
    let (mut game, cities) = game_with_capitals(2, 89_006);
    let city = cities[0];
    let valletta = add_city_state(&mut game, "Valletta");
    make_suzerain(&mut game, 1, valletta);
    install_alliance(&mut game, 0, 1, "economic", 3);
    game.players[0].techs.extend(
        ["pottery", "masonry", "bronze_working", "computers"]
            .into_iter()
            .map(Name::new),
    );
    game.players[0].faith = 1_000.0;

    let price = |game: &Game, building| game.building_faith_purchase_cost(0, city, building);
    assert_eq!(price(&game, "granary"), Some(130.0));
    assert_eq!(price(&game, "library"), None);
    assert_eq!(price(&game, "walls"), Some(80.0));
    assert_eq!(price(&game, "medieval_walls"), None, "no Walls yet");
    // Theocracy takes 15% off and the price falls to a multiple of five:
    // 110.5 here, and 65 for a Water Mill of 80 in the logged games. For the
    // Walls it adds to the half: 56 of 160, and not 68.
    let government = game.players[0].government.replace("theocracy".to_string());
    assert_eq!(price(&game, "granary"), Some(110.0));
    assert_eq!(price(&game, "walls"), Some(55.0));
    game.players[0].government = government;
    for defence in ["walls", "medieval_walls", "renaissance_walls", "tsikhe"] {
        let gold = game.building_gold_purchase_cost(0, city, defence);
        assert_eq!(gold, None, "{defence}");
    }
    // A Flood Barrier over three lowland tiles, at the price of one.
    let shore = game.cities[&city].owned_tiles.clone();
    for tile in shore
        .iter()
        .filter(|tile| **tile != game.cities[&city].pos)
        .take(3)
    {
        game.map.tiles.get_mut(tile).unwrap().coastal_lowland = 1;
    }
    let barrier = Item::Building {
        building: crate::name!("flood_barrier"),
    };
    assert_eq!(game.item_cost_for_city(0, city, &barrier), 240.0);
    assert_eq!(price(&game, "flood_barrier"), Some(160.0));

    let purchase = Action::BuyBuilding {
        city,
        building: crate::name!("walls"),
        currency: "faith".to_string(),
    };
    assert!(game.legal_actions(0).contains(&purchase));
    game.apply(0, &purchase).unwrap();
    assert!(game.cities[&city]
        .buildings
        .contains(&crate::name!("walls")));
    assert_eq!(game.players[0].faith, 920.0);
    assert_eq!(price(&game, "walls"), None, "one is enough");

    install_district(&mut game, city, "encampment");
    assert_eq!(
        game.building_faith_purchase_cost(0, city, "barracks"),
        Some(180.0)
    );
    game.players[0].alliances.clear();
    game.players[1].alliances.clear();
    assert_eq!(game.building_faith_purchase_cost(0, city, "granary"), None);
}

#[cfg(any())]
fn final_patch_envoy_thresholds_follow_active_building_tiers() {
    let (mut game, cities) = game_with_capitals(1, 89_007);
    let city = cities[0];
    let scientific = add_city_state(&mut game, "Hattusa");
    install_district(&mut game, city, "campus");
    install_district(&mut game, city, "diplomatic_quarter");
    game.cities.get_mut(&city).unwrap().buildings.extend(
        [
            "library",
            "university",
            "research_lab",
            "consulate",
            "chancery",
        ]
        .into_iter()
        .map(Name::new),
    );

    game.players[0].envoys = vec![(scientific, 1)];
    assert_close(game.envoy_yields(0, &game.cities[&city]).science, 2.0);
    game.players[0].envoys = vec![(scientific, 3)];
    assert_close(game.envoy_yields(0, &game.cities[&city]).science, 6.0);
    game.players[0].envoys = vec![(scientific, 6)];
    assert_close(game.envoy_yields(0, &game.cities[&city]).science, 12.0);

    game.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("library"));
    assert_close(game.envoy_yields(0, &game.cities[&city]).science, 11.0);
}

#[cfg(any())]
fn trade_envoys_double_each_independent_commercial_and_harbor_tier() {
    let (mut game, cities) = game_with_capitals(1, 89_008);
    let city = cities[0];
    let trade = add_city_state(&mut game, "Zanzibar");
    install_district(&mut game, city, "commercial_hub");
    install_district(&mut game, city, "harbor");
    install_district(&mut game, city, "diplomatic_quarter");
    game.cities.get_mut(&city).unwrap().buildings.extend(
        [
            "market",
            "lighthouse",
            "bank",
            "shipyard",
            "stock_exchange",
            "seaport",
            "consulate",
            "chancery",
        ]
        .into_iter()
        .map(Name::new),
    );

    game.players[0].envoys = vec![(trade, 1)];
    assert_close(game.envoy_yields(0, &game.cities[&city]).gold, 6.0);
    game.players[0].envoys = vec![(trade, 3)];
    assert_close(game.envoy_yields(0, &game.cities[&city]).gold, 18.0);
    game.players[0].envoys = vec![(trade, 6)];
    assert_close(game.envoy_yields(0, &game.cities[&city]).gold, 36.0);
}

#[cfg(any())]
fn production_envoys_obey_unit_and_infrastructure_queues() {
    let (mut game, cities) = game_with_capitals(1, 89_009);
    let city = cities[0];
    let state = add_city_state(&mut game, "Carthage");
    game.players[0].envoys = vec![(state, 6)];
    install_district(&mut game, city, "encampment");
    install_district(&mut game, city, "industrial_zone");
    install_district(&mut game, city, "diplomatic_quarter");
    game.cities.get_mut(&city).unwrap().buildings.extend(
        [
            "barracks",
            "armory",
            "military_academy",
            "consulate",
            "chancery",
        ]
        .into_iter()
        .map(Name::new),
    );
    game.cities.get_mut(&city).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("warrior"),
    }];
    assert_close(game.envoy_yields(0, &game.cities[&city]).production, 12.0);
    game.cities.get_mut(&city).unwrap().queue = vec![Item::Building {
        building: crate::name!("granary"),
    }];
    assert_close(game.envoy_yields(0, &game.cities[&city]).production, 0.0);

    game.players[state].civ = "Auckland".to_string();
    game.cities.get_mut(&city).unwrap().buildings = [
        "workshop",
        "factory",
        "coal_power_plant",
        "consulate",
        "chancery",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    assert_close(game.envoy_yields(0, &game.cities[&city]).production, 12.0);
    game.cities.get_mut(&city).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("warrior"),
    }];
    assert_close(game.envoy_yields(0, &game.cities[&city]).production, 0.0);
}

#[cfg(any())]
fn kilwa_yields_match_separate_counts_for_mixed_types_and_a_projected_city() {
    let (mut game, capitals) = game_with_capitals(2, 89_071);
    let kinds = [
        "scientific",
        "cultural",
        "trade",
        "religious",
        "industrial",
        "militaristic",
    ];
    let groups: Vec<_> = kinds
        .iter()
        .map(|&kind| {
            let names: Vec<_> = game
                .rules
                .city_states
                .roster
                .iter()
                .filter(|state| state.kind == kind)
                .take(3)
                .map(|state| state.name.clone())
                .collect();
            assert_eq!(names.len(), 3);
            names
                .iter()
                .map(|name| add_city_state(&mut game, name))
                .collect::<Vec<_>>()
        })
        .collect();
    let host = capitals[0];
    let key = crate::name!("kilwa_kisiwani");
    let check = |game: &Game, city: &City| {
        let mut expect = Yields {
            food: 3.0,
            production: 5.0,
            gold: 1.0,
            science: -6.0,
            culture: 2.5,
            faith: 4.0,
        };
        let mut actual = expect;
        let old = |kind| game.kilwa_type_bonus_pct(city.owner, city, kind);
        expect.science += old("scientific");
        expect.culture += old("cultural");
        expect.gold += old("trade");
        expect.faith += old("religious");
        game.add_kilwa_yield_pct(city, &mut actual);
        assert_eq!(actual, expect);
    };
    for offset in 0..4 {
        game.players[0].envoys.clear();
        for (i, minors) in groups.iter().enumerate() {
            for &minor in minors.iter().take((i + offset) % 4) {
                make_suzerain(&mut game, 0, minor);
            }
        }
        for built in [false, true] {
            let city = game.cities.get_mut(&host).unwrap();
            if built {
                city.wonders.insert(key, city.pos);
            } else {
                city.wonders.remove(&key);
            }
            let _memo = game.query_memo();
            check(&game, &game.cities[&host]);
            let mut projected = game.cities[&host].clone();
            projected.wonders.remove(&key);
            check(&game, &projected);
            check(&game, &game.cities[&capitals[1]]);
        }
    }
}

#[cfg(any())]
fn kilwa_scales_total_type_yields_and_matching_production_categories() {
    let (mut game, cities) = game_with_capitals(1, 89_010);
    let host = cities[0];
    let second_position = game
        .map
        .tiles
        .iter()
        .find_map(|(position, tile)| {
            (tile.owner_city.is_none()
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.wdist(game.cities[&host].pos, *position) >= 4)
                .then_some(*position)
        })
        .unwrap();
    let second = game.found_city_for(0, second_position, Some("Kilwa Reach".to_string()));
    let first_state = add_city_state(&mut game, "Hattusa");
    let second_state = add_city_state(&mut game, "Stockholm");
    game.players[0].envoys = vec![(first_state, 3), (second_state, 3)];
    let host_position = game.cities[&host].pos;
    game.cities
        .get_mut(&host)
        .unwrap()
        .wonders
        .insert(crate::name!("kilwa_kisiwani"), host_position);

    let mut without_kilwa = game.clone();
    without_kilwa
        .cities
        .get_mut(&host)
        .unwrap()
        .wonders
        .remove(&Name::new("kilwa_kisiwani"));
    // Percentage modifiers SUM (Firaxis's `ADJUST_CITY_YIELD_MODIFIER`), so
    // Kilwa's 30 / 15 join whatever band and handicap the city already
    // carries rather than multiplying on top of them.
    let other_pct = |game: &Game, city: u32| {
        (game.amenity_yield_mult(&game.cities[&city]) - 1.0) * 100.0
            + (Game::loyalty_yield_mult(game.cities[&city].loyalty) - 1.0) * 100.0
            + game.handicap_yield_pct(0).science
    };
    for (city, kilwa_pct) in [(host, 30.0), (second, 15.0)] {
        let other = other_pct(&without_kilwa, city);
        let base = without_kilwa.city_yields(city).science / (1.0 + other / 100.0);
        assert_close(
            game.city_yields(city).science,
            base * (1.0 + (other + kilwa_pct) / 100.0),
        );
    }

    game.players[first_state].civ = "Kabul".to_string();
    game.players[second_state].civ = "Carthage".to_string();
    let unit = Item::Unit {
        unit: crate::name!("warrior"),
    };
    let pct = |city: u32, order| game.order_production_pct(&game.cities[&city], order);
    assert_eq!(pct(host, OrderKind::Unit), 30.0);
    assert_eq!(pct(second, OrderKind::Unit), 15.0);
    assert_eq!(pct(host, OrderKind::Building), 0.0, "for Industrial ones");
    assert_eq!(game.item_prod_mult(0, host, Some(&unit)), 1.0);
    let ordered = game.city_production_for_item(host, &unit);
    assert!(ordered > game.city_yields(host).production);
}

#[cfg(any())]
fn envoy_income_follows_amanis_post_even_without_any_stored_envoys() {
    let (mut game, cities) = game_with_capitals(3, 89_014);
    game.turn = 25;
    for (pid, name) in [(1, "Geneva"), (2, "Kumasi")] {
        game.players[pid].is_minor = true;
        game.players[pid].civ = name.into();
    }
    let check = |g: &Game, science, culture| {
        let city = &g.cities[&cities[0]];
        let income = g.envoy_yields(0, city);
        assert_eq!(income, g.envoy_yields_reading_every_type(0, city));
        assert_eq!(income.science > 0.0, science);
        assert_eq!(income.culture > 0.0, culture);
    };
    assert!(game.players[0].envoys.is_empty());
    check(&game, false, false);
    game.players[0].governor_roster.insert(
        "amani".into(),
        GovernorState {
            city: Some(cities[1]),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: Default::default(),
        },
    );
    game.sync_governor_cities(0);
    assert_eq!(game.envoys_at(0, 1), 2);
    check(&game, true, false);
    let amani = game.players[0].governor_roster.get_mut("amani").unwrap();
    amani.city = Some(cities[2]);
    amani.promotions.insert("puppeteer".into());
    game.sync_governor_cities(0);
    assert_eq!(game.envoys_at(0, 2), 4);
    check(&game, false, true);
    game.players[0].envoys = vec![(1, 1), (2, 1)];
    assert_eq!(game.envoys_at(0, 2), 6);
    check(&game, true, true);
    game.at_war.insert(pair(0, 2));
    check(&game, true, false);
    game.at_war.clear();
    game.players[0].envoys.clear();
    game.players[0]
        .governor_roster
        .get_mut("amani")
        .unwrap()
        .disabled_until = 26;
    check(&game, false, false);
}

#[cfg(any())]
fn a_city_state_at_war_with_the_seat_suspends_its_envoy_bonuses() {
    // Ostia's "+2 from Consulate" Culture (Caguana, three Envoys) went to
    // nothing the turn Caguana was brought into a war against us and came back
    // with the peace (run civvis-20260816T223457Z t90 / t98); the capital's
    // point from the same city-state moved with it.
    let (mut game, cities) = game_with_capitals(1, 89_012);
    let capital = cities[0];
    let kumasi = add_city_state(&mut game, "Kumasi");
    make_suzerain(&mut game, 0, kumasi);
    let plain = game.envoy_yields(0, &game.cities[&capital]);
    assert!(
        plain.culture > 0.0,
        "a cultural city-state at three Envoys pays the capital"
    );
    game.at_war.insert(pair(0, kumasi));
    let at_war = game.envoy_yields(0, &game.cities[&capital]);
    assert_eq!(at_war, Yields::default(), "nothing while at war");
    game.at_war.remove(&pair(0, kumasi));
    assert_eq!(
        game.envoy_yields(0, &game.cities[&capital]),
        plain,
        "and all of it back at peace"
    );
}

#[cfg(any())]
fn leading_sent_envoys_expand_borders_and_strengthen_the_city_state() {
    let (mut game, major_cities) = game_with_capitals(2, 89_011);
    let minor = add_city_state(&mut game, "Geneva");
    let minor_position = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| {
            tile.owner_city.is_none() && game.rules.is_passable(tile) && !game.rules.is_water(tile)
        })
        .map(|(position, _)| *position)
        .max_by_key(|position| {
            major_cities
                .iter()
                .map(|city| game.wdist(game.cities[city].pos, *position))
                .sum::<i32>()
        })
        .unwrap();
    let minor_city = game.found_city_for(minor, minor_position, None);
    let initial_tiles = game.cities[&minor_city].owned_tiles.len();
    game.record_contact(0, minor);
    game.record_contact(1, minor);
    // The border-growth scenario starts from deliberate sends only.
    game.players[0].envoys.clear();
    game.players[1].envoys.clear();

    game.players[0].envoys_free = 2;
    game.do_send_envoy(0, minor).unwrap();
    assert_eq!(game.cities[&minor_city].owned_tiles.len(), initial_tiles);
    game.do_send_envoy(0, minor).unwrap();
    assert_eq!(
        game.cities[&minor_city].owned_tiles.len(),
        initial_tiles + 1
    );

    game.players[1].envoys_free = 3;
    game.do_send_envoy(1, minor).unwrap();
    game.do_send_envoy(1, minor).unwrap();
    assert_eq!(
        game.cities[&minor_city].owned_tiles.len(),
        initial_tiles + 1,
        "a first Envoy and a later tie do not expand borders"
    );
    game.do_send_envoy(1, minor).unwrap();
    assert_eq!(
        game.cities[&minor_city].owned_tiles.len(),
        initial_tiles + 2
    );
    assert_eq!(game.suzerain_of(minor), Some(1));

    install_district(&mut game, minor_city, "encampment");
    {
        let city = game.cities.get_mut(&minor_city).unwrap();
        city.encampment_hp = 100;
        city.encampment_wall_hp = 100;
    }
    let warrior = game.spawn_unit("warrior", minor, minor_position);
    let mut without_envoys = game.clone();
    without_envoys.players[1].envoys.clear();
    // The largest delegation counts, whoever sent it: the other one is left, with 2.
    assert_close(
        game.city_strength(minor_city) - without_envoys.city_strength(minor_city),
        1.0,
    );
    without_envoys.players[0].envoys.clear();
    // The city's own strength, not its units': the host's combat previews
    // name no Envoy in any blow with a city-state's unit.
    assert_close(
        game.unit_strength(&game.units[&warrior], true)
            - without_envoys.unit_strength(&without_envoys.units[&warrior], true),
        0.0,
    );
    assert_close(
        game.city_strength(minor_city) - without_envoys.city_strength(minor_city),
        3.0,
    );
    let encampment = game
        .city_district_family_position(&game.cities[&minor_city], crate::name!("encampment"))
        .expect("the encampment stands");
    assert_close(
        game.defending_district_strength(minor_city, encampment)
            - without_envoys.defending_district_strength(minor_city, encampment),
        3.0,
    );

    game.players[1].gold = 1_000.0;
    game.do_levy_military(1, minor).unwrap();
    assert_eq!(game.units[&warrior].owner, 1);
    assert_eq!(game.units[&warrior].levied_from, Some(minor));
    let mut levied_without_envoys = game.clone();
    levied_without_envoys.players[1].envoys.clear();
    assert_close(
        game.unit_strength(&game.units[&warrior], true)
            - levied_without_envoys.unit_strength(&levied_without_envoys.units[&warrior], true),
        0.0,
    );
}

#[cfg(any())]
fn brussels_hong_kong_and_muscat_pay_wonders_projects_and_amenities() {
    let (mut game, cities) = game_with_capitals(2, 89_010);
    let city = cities[0];
    let brussels = add_city_state(&mut game, "Brussels");

    // +15% Production towards wonders.
    let wonder = Item::Wonder {
        wonder: crate::name!("pyramids"),
        pos: game.cities[&city].pos,
    };
    let before = game.item_prod_mult(0, city, Some(&wonder));
    make_suzerain(&mut game, 0, brussels);
    assert_close(game.item_prod_mult(0, city, Some(&wonder)), before + 0.15);

    // +20% Production towards city projects, and not towards wonders.
    game.players[brussels].civ = "Hong Kong".to_string();
    let project = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    let base = {
        game.players[0].envoys.clear();
        game.item_prod_mult(0, city, Some(&project))
    };
    make_suzerain(&mut game, 0, brussels);
    assert_close(game.item_prod_mult(0, city, Some(&project)), base + 0.20);
    assert_close(game.item_prod_mult(0, city, Some(&wonder)), before);

    // +1 Amenity in cities with a Commercial Hub, and nothing without one.
    game.players[brussels].civ = "Muscat".to_string();
    let without = game.city_local_amenities(&game.cities[&city]);
    install_district(&mut game, city, "commercial_hub");
    let with_hub = game.city_local_amenities(&game.cities[&city]);
    game.players[0].envoys.clear();
    let unsuzerained = game.city_local_amenities(&game.cities[&city]);
    assert_eq!(
        with_hub,
        unsuzerained + 1,
        "Muscat paid nothing for the Commercial Hub"
    );
    assert!(with_hub > without || unsuzerained > without);
}

#[cfg(any())]
fn preslav_pays_loyalty_for_each_line_of_encampment_building() {
    // Both expansions' RemoveData delete the Base kit (+5 cavalry on hills).
    let (mut game, cities) = game_with_capitals(2, 89_011);
    let city = cities[0];
    let preslav = add_city_state(&mut game, "Preslav");
    install_district(&mut game, city, "encampment");
    let build = |game: &mut Game, building: Name| {
        game.cities.get_mut(&city).unwrap().buildings.push(building);
    };
    let baseline = game.loyalty_change_for_city(0, city).delta;

    build(&mut game, crate::name!("barracks"));
    assert_close(game.loyalty_change_for_city(0, city).delta, baseline);
    make_suzerain(&mut game, 0, preslav);
    assert_close(game.loyalty_change_for_city(0, city).delta, baseline + 2.0);

    // A Barracks and a Stable are one `TEST_ANY` row.
    build(&mut game, crate::name!("stable"));
    assert_close(game.loyalty_change_for_city(0, city).delta, baseline + 2.0);
    build(&mut game, crate::name!("armory"));
    assert_close(game.loyalty_change_for_city(0, city).delta, baseline + 4.0);
    build(&mut game, crate::name!("military_academy"));
    assert_close(game.loyalty_change_for_city(0, city).delta, baseline + 6.0);
}

#[cfg(any())]
fn a_city_state_runs_the_shipped_default_kit() {
    // `MINOR_CIV_DEFAULT_TRAIT` in Leaders.xml.
    let (mut game, cities) = game_with_capitals(2, 89_012);
    let city = cities[1];
    let minor = add_city_state(&mut game, "Geneva");
    let unit = |unit: Name| Item::Unit { unit };
    let building = |building: Name| Item::Building { building };

    let builder = game.item_prod_mult(minor, city, Some(&unit(crate::name!("builder"))));
    assert_close(builder, 3.0);
    for walls in [
        crate::name!("walls"),
        crate::name!("medieval_walls"),
        crate::name!("renaissance_walls"),
    ] {
        assert_close(
            game.item_prod_mult(minor, city, Some(&building(walls))),
            3.0,
        );
    }
    let monument = game.item_prod_mult(minor, city, Some(&building(crate::name!("monument"))));
    assert_close(monument, 1.0);

    // Military units only while it holds fewer than 10 of them.
    let warrior = unit(crate::name!("warrior"));
    assert_close(game.item_prod_mult(minor, city, Some(&warrior)), 3.0);
    let sites: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|position| game.city_at(*position).is_none())
        .take(10)
        .collect();
    for site in sites {
        game.spawn_unit("warrior", minor, site);
    }
    assert_close(game.item_prod_mult(minor, city, Some(&warrior)), 1.0);

    // Upgrades cost a city-state neither Gold nor resources; a major still pays.
    assert_eq!(game.upgrade_costs(minor, 100.0, 5.0), (0.0, 0.0));
    assert_eq!(game.upgrade_costs(0, 100.0, 5.0), (100.0, 5.0));

    // And its cities make half the Production.
    let major = game.city_yields(city).production;
    assert!(major > 0.0);
    game.players[1].is_minor = true;
    let halved = game.city_yields(city).production;
    assert!(
        (halved - major * 0.5).abs() < 0.51,
        "{major} Production as a major, {halved} as a city-state"
    );
}

#[cfg(any())]
fn cardiff_pays_power_for_each_harbor_building() {
    let (mut game, cities) = game_with_capitals(2, 89_051);
    let city = cities[0];
    install_district(&mut game, city, "harbor");
    let cardiff = add_city_state(&mut game, "Cardiff");
    let unbonused = game.city_renewable_power(&game.cities[&city]);
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("lighthouse"));
    assert_close(game.city_renewable_power(&game.cities[&city]), unbonused);
    make_suzerain(&mut game, 0, cardiff);
    assert_close(
        game.city_renewable_power(&game.cities[&city]),
        unbonused + 2.0,
    );
    for (building, expected) in [
        (crate::name!("shipyard"), 4.0),
        (crate::name!("seaport"), 6.0),
    ] {
        game.cities.get_mut(&city).unwrap().buildings.push(building);
        assert_close(
            game.city_renewable_power(&game.cities[&city]),
            unbonused + expected,
        );
    }
}

#[cfg(any())]
fn holy_cities_press_four_times_and_jerusalem_makes_every_holy_site_one() {
    let (mut game, cities) = game_with_capitals(2, 89_052);
    let (source, target) = (cities[0], cities[1]);
    let beside = game.nbrs(game.cities[&source].pos)[0];
    game.cities.get_mut(&target).unwrap().pos = beside;
    let faith = "test_faith".to_string();
    game.players[0].religion = Some(faith.clone());
    game.cities
        .get_mut(&source)
        .unwrap()
        .pressure
        .insert(faith.clone(), 100.0);
    let gained = |game: &mut Game| {
        let read = |game: &Game| {
            game.cities[&target]
                .pressure
                .get(&faith)
                .copied()
                .unwrap_or(0.0)
        };
        let before = read(game);
        game.process_pressure(0);
        read(game) - before
    };
    assert_close(gained(&mut game), 1.0);
    game.players[0].holy_city = Some(source);
    assert_close(gained(&mut game), 4.0);
    game.players[0].holy_city = None;
    install_district(&mut game, source, "holy_site");
    assert_close(gained(&mut game), 2.0);
    let jerusalem = add_city_state(&mut game, "Jerusalem");
    make_suzerain(&mut game, 0, jerusalem);
    assert_close(gained(&mut game), 4.0);
}

#[cfg(any())]
fn a_levy_follows_the_game_speed_and_sumerias_discount() {
    let (mut game, _) = game_with_capitals(2, 89_053);
    let minor = add_city_state(&mut game, "Geneva");
    make_suzerain(&mut game, 0, minor);
    let site = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.city_at(*position).is_none())
        .unwrap();
    game.spawn_unit("warrior", minor, site);
    let standard = game.levy_cost(0, minor).unwrap();
    game.game_speed = GameSpeed::Online;
    let online = game.levy_cost(0, minor).unwrap();
    assert_close(online, game.game_speed.scale(standard));
    assert!(online < standard);
    game.players[0].civ = "Sumeria".to_string();
    assert_close(game.levy_cost(0, minor).unwrap(), online * 0.5);
}

#[cfg(any())]
fn levying_an_army_costs_gold_once_and_returns_the_units_to_the_minor_bill() {
    let (mut game, _) = game_with_capitals(2, 89_116);
    game.players[0].gold = 10_000.0;
    let minor = add_city_state(&mut game, "Geneva");
    make_suzerain(&mut game, 0, minor);
    let site = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.city_at(*pos).is_none() && game.unit_ids_at(*pos).is_empty())
        .unwrap();
    let id = game.spawn_unit("musketman", minor, site);
    let own = game.unit_gold_maintenance(0);
    let home = game.unit_gold_maintenance(minor);
    assert!(home > 0.0);
    let price = game.levy_cost(0, minor).unwrap();
    assert!(price > 0.0);
    game.do_levy_military(0, minor).unwrap();
    assert_close(game.players[0].gold, 10_000.0 - price);
    assert_eq!(game.units[&id].owner, 0);
    assert_close(game.unit_gold_maintenance(0), own);
    game.turn = game.units[&id].levied_until;
    game.process_levies(0);
    assert_eq!(game.units[&id].owner, minor);
    assert_close(game.unit_gold_maintenance(minor), home);
    assert_close(game.unit_gold_maintenance(0), own);
}

/// `ba6380` in the installed library: a unit with any strength, or one of the
/// class SUPPORT, is priced and levied. A Builder is neither.
#[cfg(any())]
fn a_battering_ram_is_hired_with_the_army_and_a_builder_is_not() {
    let (mut game, _) = game_with_capitals(2, 89_118);
    game.players[0].gold = 10_000.0;
    let minor = add_city_state(&mut game, "Geneva");
    make_suzerain(&mut game, 0, minor);
    let sites: Vec<_> = (game.map.tiles.keys().copied())
        .filter(|pos| game.city_at(*pos).is_none() && game.unit_ids_at(*pos).is_empty())
        .take(3)
        .collect();
    let warrior = game.spawn_unit("warrior", minor, sites[0]);
    let alone = game.levy_cost(0, minor).unwrap();
    let builder = game.spawn_unit("builder", minor, sites[1]);
    assert_eq!(game.levy_cost(0, minor), Some(alone));
    let ram = game.spawn_unit("battering_ram", minor, sites[2]);
    assert!(game.levy_cost(0, minor).unwrap() > alone);
    game.do_levy_military(0, minor).unwrap();
    let owners = [warrior, ram, builder].map(|unit| game.units[&unit].owner);
    assert_eq!(owners, [0, 0, minor]);
}

/// The host refuses a second levy while the first runs (52 refusals in 72 live
/// games, all within the contract's term), also when its units have all died.
#[cfg(any())]
fn a_city_states_army_is_hired_once_at_a_time() {
    let (mut game, _) = game_with_capitals(2, 89_117);
    game.players[0].gold = 10_000.0;
    let minor = add_city_state(&mut game, "Geneva");
    make_suzerain(&mut game, 0, minor);
    let sites: Vec<_> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| game.city_at(*pos).is_none() && game.unit_ids_at(*pos).is_empty())
        .take(2)
        .collect();
    let hired = game.spawn_unit("warrior", minor, sites[0]);
    game.do_levy_military(0, minor).unwrap();
    let until = game.units[&hired].levied_until;
    game.remove_unit(hired);
    let next = game.spawn_unit("warrior", minor, sites[1]);
    assert_eq!(game.levy_cost(0, minor), None);
    let gold = game.players[0].gold;
    assert!(game.do_levy_military(0, minor).is_err());
    assert_close(game.players[0].gold, gold);

    game.turn = until - 1;
    game.process_levies(0);
    assert_eq!(game.levy_cost(0, minor), None, "the last turn of the term");
    game.turn = until;
    game.process_levies(0);
    assert_eq!(game.players[minor].levy_contract, None);
    game.do_levy_military(0, minor).unwrap();
    assert_eq!(game.units[&next].owner, 0);

    // A new Suzerain is not bound by the old one's contract.
    game.players[0].envoys.retain(|(id, _)| *id != minor);
    make_suzerain(&mut game, 1, minor);
    game.process_levies(0);
    assert_eq!(game.players[minor].levy_contract, None);
    assert_eq!(game.units[&next].owner, minor);
    assert!(game.levy_cost(1, minor).is_some());
}

/// A live seat prices only the units it sees; the host prices them all.
#[cfg(any())]
fn the_hosts_levy_answer_replaces_our_price_on_its_own_turn() {
    let (mut game, _) = game_with_capitals(2, 89_118);
    let minor = add_city_state(&mut game, "Geneva");
    make_suzerain(&mut game, 0, minor);
    let site = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.city_at(*pos).is_none() && game.unit_ids_at(*pos).is_empty())
        .unwrap();
    game.spawn_unit("warrior", minor, site);
    let ours = game.levy_cost(0, minor).unwrap();
    let answer = |game: &mut Game, price: Option<f64>| {
        let turn = game.turn;
        Arc::make_mut(&mut Arc::make_mut(&mut game.host).host_levy_quotes)
            .insert((0, minor), (turn, price));
    };
    answer(&mut game, Some(935.0));
    assert_eq!(game.levy_cost(0, minor), Some(935.0));
    game.players[0].gold = 900.0;
    assert!(game.do_levy_military(0, minor).is_err());
    answer(&mut game, None);
    assert_eq!(game.levy_cost(0, minor), None);
    game.turn += 1;
    assert_eq!(game.levy_cost(0, minor), Some(ours));
}

#[cfg(any())]
fn raven_king_movement_and_strength_follow_only_active_hungarian_levies() {
    let (mut game, _) = game_with_capitals(2, 89_115);
    game.game_speed = GameSpeed::Online;
    game.players[0].civ = "Hungary".to_string();
    game.players[0].gold = 10_000.0;
    let minor = add_city_state(&mut game, "Geneva");
    make_suzerain(&mut game, 0, minor);
    let sites: Vec<_> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            !game.rules.is_water(tile)
                && game.rules.is_passable(tile)
                && game.city_at(**pos).is_none()
                && game.unit_ids_at(**pos).is_empty()
        })
        .map(|(pos, _)| *pos)
        .take(4)
        .collect();
    let musket = game.spawn_unit("musketman", minor, sites[0]);
    let cannon = game.spawn_unit("field_cannon", minor, sites[1]);
    let bombard = game.spawn_unit("bombard", minor, sites[2]);
    let domestic = game.spawn_unit("musketman", 0, sites[3]);
    let domestic_moves = game.unit_max_moves(domestic);
    let domestic_strength = game.unit_strength(&game.units[&domestic], false);

    // Suzerainty is not a levy. Native Raven King previews start only after
    // those units are transferred, and a Hungarian trained unit never gets it.
    let returned_moves = game.unit_max_moves(musket);
    assert_close(game.levied_unit_combat_strength(&game.units[&musket]), 0.0);
    game.do_levy_military(0, minor).unwrap();
    let mut ordinary_levy = game.clone();
    ordinary_levy.players[0].civ = "Rome".to_string();
    for id in [musket, cannon, bombard] {
        assert_eq!(game.units[&id].levied_from, Some(minor));
        assert_close(
            game.unit_max_moves(id) - ordinary_levy.unit_max_moves(id),
            2.0,
        );
        for defending in [false, true] {
            assert_close(
                game.unit_strength(&game.units[&id], defending)
                    - ordinary_levy.unit_strength(&ordinary_levy.units[&id], defending),
                5.0,
            );
        }
    }
    assert_close(
        game.unit_ranged_strength(&game.units[&cannon])
            - ordinary_levy.unit_ranged_strength(&ordinary_levy.units[&cannon]),
        5.0,
    );
    assert_close(
        game.unit_bombard_strength(&game.units[&bombard])
            - ordinary_levy.unit_bombard_strength(&ordinary_levy.units[&bombard]),
        5.0,
    );
    assert_close(game.unit_max_moves(domestic), domestic_moves);
    assert_close(
        game.unit_strength(&game.units[&domestic], false),
        domestic_strength,
    );

    // The host's fresh-turn allowance already includes Raven King.
    let host_moves = game.unit_max_moves(musket) + 1.0;
    Arc::make_mut(&mut game.host_unit_facts).insert(
        musket,
        HostUnitFacts {
            max_moves: Some(host_moves),
            ..HostUnitFacts::default()
        },
    );
    assert_close(game.unit_max_moves(musket), host_moves);
    Arc::make_mut(&mut game.host_unit_facts).remove(&musket);

    game.turn = game.units[&musket].levied_until;
    game.process_levies(0);
    assert_eq!(game.units[&musket].owner, minor);
    assert_eq!(game.units[&musket].levied_from, None);
    assert_close(game.unit_max_moves(musket), returned_moves);
    assert_close(game.levied_unit_combat_strength(&game.units[&musket]), 0.0);
}

#[cfg(any())]
fn tamars_envoys_count_double_for_the_faith_of_most_of_the_empire() {
    let (mut game, cities) = game_with_capitals(2, 89_054);
    let minor = add_city_state(&mut game, "Geneva");
    let site = game
        .map
        .tiles
        .iter()
        .find(|(position, tile)| {
            !game.rules.is_water(tile)
                && game.rules.is_passable(tile)
                && game.city_at(**position).is_none()
                && game.unit_ids_at(**position).is_empty()
        })
        .map(|(position, _)| *position)
        .unwrap();
    let city = game.found_city_for(minor, site, None);
    game.record_contact(0, minor);
    // Meeting a city-state grants the first-discovery Envoy; this test counts
    // only the ones sent below.
    game.players[0].envoys.clear();
    game.players[0].civ = "Georgia".to_string();
    game.players[0].religion = Some("founded".to_string());
    let mut landed = |ours: &str, theirs: &str| {
        for (city, religion) in [(cities[0], ours), (city, theirs)] {
            let city = game.cities.get_mut(&city).unwrap();
            city.pressure = BTreeMap::from([(religion.to_string(), 1_000.0)]);
        }
        game.players[0].envoys.clear();
        game.players[0].envoys_free = 1;
        game.do_send_envoy(0, minor).unwrap();
        game.raw_envoys_at(0, minor)
    };
    assert_eq!(landed("founded", "founded"), 2);
    assert_eq!(landed("followed", "followed"), 2);
    assert_eq!(
        landed("followed", "founded"),
        1,
        "founding it is not enough"
    );
}

#[cfg(any())]
fn mitla_grows_campus_cities_and_taruga_counts_resource_kinds_not_tiles() {
    let (mut game, cities) = game_with_capitals(2, crate::rng::fixture_seed("MITLA", 89_029));
    let city = cities[0];
    let minor = add_city_state(&mut game, "Mitla");
    make_suzerain(&mut game, 0, minor);

    // Mitla pays nothing until the city actually has a Campus.
    assert!(!game.city_has_active_district_family(&game.cities[&city], crate::name!("campus")));
    install_district(&mut game, city, "campus");
    assert!(game.city_has_active_district_family(&game.cities[&city], crate::name!("campus")));

    // Taruga scales on distinct improved Strategic resources.
    game.players[minor].civ = "Taruga".to_string();
    let owned = game.cities[&city].owned_tiles.to_vec();
    let plain: Vec<Pos> = owned
        .into_iter()
        .filter(|pos| *pos != game.cities[&city].pos)
        .filter(|pos| {
            game.map
                .get(*pos)
                .is_some_and(|tile| !game.rules.is_water(tile) && tile.district.is_none())
        })
        .take(3)
        .collect();
    assert!(
        plain.len() >= 3,
        "the capital needs three workable land tiles"
    );
    // Level the city's whole workable ring, not just the three tiles about to
    // carry the resources. Taruga's bonus is a *percentage* of the city's
    // Science, and `city_yields` re-picks which tiles the Citizens work every
    // time it is called: improving one tile can move a Citizen off a lake or a
    // rainforest and swamp the 5% step this case is measuring. With every ring
    // tile paying the same, an assignment that reshuffles cannot move Science
    // and only the percentage is left.
    let ring: Vec<Pos> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|pos| *pos != game.cities[&city].pos)
        .collect();
    for pos in &ring {
        let Some(tile) = game.map.tiles.get_mut(pos) else {
            continue;
        };
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    // And take its Citizens off the ring entirely. This case is about the
    // *percentage*: Taruga pays 5% per distinct improved Strategic the city
    // owns, whether or not anybody is standing on it. A city with Citizens to
    // place re-picks where they stand every time `city_yields` runs, and a
    // fresh Mine is enough to move one — off the Campus, onto the ore — which
    // changes the Science being multiplied and swamps the step.
    game.cities.get_mut(&city).unwrap().pop = 0;
    for resource in ["iron", "niter"] {
        let tech = game.rules.resources[resource].tech.unwrap();
        game.players[0].techs.insert(tech);
    }
    let base = game.city_yields(city).science;

    // Two mined Iron is one kind, so one 5% step.
    for pos in &plain[..2] {
        let tile = game.map.tiles.get_mut(pos).unwrap();
        tile.resource = Some(crate::name!("iron"));
        tile.improvement = Some(Name::new(&game.rules.resources["iron"].improvement));
    }
    let one_kind = game.city_yields(city).science;

    // A second kind is a second step.
    let third = plain[2];
    let tile = game.map.tiles.get_mut(&third).unwrap();
    tile.resource = Some(crate::name!("niter"));
    tile.improvement = Some(Name::new(&game.rules.resources["niter"].improvement));
    let two_kinds = game.city_yields(city).science;
    assert!(
        two_kinds > one_kind && one_kind > base,
        "Taruga did not scale: base {base}, one kind {one_kind}, two kinds {two_kinds}"
    );
    // The second step is the same size as the first: 5% of the pre-bonus total.
    assert_close(two_kinds - one_kind, one_kind - base);
    // Any improvement will do, but not a pillaged one, and not on a resource its
    // player cannot see.
    let science = |edit: &dyn Fn(&mut Game)| {
        let mut game = game.clone();
        edit(&mut game);
        game.city_yields(city).science
    };
    let tile = |game: &mut Game, edit: &dyn Fn(&mut Tile)| {
        edit(game.map.tiles.get_mut(&third).unwrap());
    };
    let farm = crate::name!("farm");
    let farmed = science(&|game| tile(game, &|tile| tile.improvement = Some(farm)));
    assert_close(farmed, two_kinds);
    let pillaged = science(&|game| tile(game, &|tile| tile.pillaged = true));
    assert_close(pillaged, one_kind);
    let unseen = science(&|game| {
        let tech = game.rules.resources["niter"].tech.unwrap();
        game.players[0].techs.remove(&tech);
    });
    assert_close(unseen, one_kind);
}

/// Hattusa pays for a resource its Suzerain has none *improved* of. A City Center
/// and a district leave it standing, and so does a pillaged improvement.
#[cfg(any())]
fn hattusa_pays_until_an_improvement_stands_on_the_resource() {
    let (mut game, cities) = game_with_capitals(1, 89_004);
    let city = cities[0];
    let minor = add_city_state(&mut game, "Hattusa");
    make_suzerain(&mut game, 0, minor);
    game.players[0].techs.insert(crate::name!("bronze_working"));
    for position in game.cities[&city].owned_tiles.clone() {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        (tile.resource, tile.improvement) = (None, None);
    }
    let center = game.cities[&city].pos;
    let site = owned_non_center_site(&game, city);
    let iron = |at: Pos, improvement: Option<&str>, pillaged: bool| {
        let mut game = game.clone();
        let tile = game.map.tiles.get_mut(&at).unwrap();
        tile.resource = Some(crate::name!("iron"));
        tile.improvement = improvement.map(Name::new);
        tile.pillaged = pillaged;
        game.strategic_resource_rate(0, "iron")
    };
    assert_close(iron(site, None, false), 2.0);
    // Two for the source the city stands on, and two from Hattusa.
    assert_close(iron(center, None, false), 4.0);
    assert_close(iron(site, Some("mine"), false), 2.0);
    assert_close(iron(site, Some("mine"), true), 2.0);
    assert_close(iron(site, Some("farm"), false), 0.0);
}

/// `REQUIREMENT_PLOT_ADJACENT_TO_WONDER` asks for a wonder of the Sphinx's own
/// player.
#[cfg(any())]
fn a_sphinx_has_its_faith_from_its_own_players_wonder() {
    let (mut game, cities) = game_with_capitals(2, 89_004);
    let site = owned_non_center_site(&game, cities[0]);
    prepare_improvement_site(&mut game, site, "desert", false);
    game.map.tiles.get_mut(&site).unwrap().improvement = Some(crate::name!("sphinx"));
    let beside = game.nbrs(site);
    let beside = beside
        .into_iter()
        .find(|pos| *pos != game.cities[&cities[0]].pos);
    let beside = beside.unwrap();
    let faith = |wonder: bool, holder: u32| {
        let mut game = game.clone();
        let tile = game.map.tiles.get_mut(&beside).unwrap();
        tile.wonder = wonder.then(|| crate::name!("pyramids"));
        tile.owner_city = Some(holder);
        let tile = &game.map.tiles[&site];
        game.player_tile_yields(0, site, tile).faith
    };
    let bare = faith(false, cities[0]);
    assert_close(faith(true, cities[0]), bare + 2.0);
    assert_close(faith(true, cities[1]), bare);
}

/// Nan Madol's `MODIFIER_PLAYER_DISTRICTS_ADJUST_YIELD_CHANGE` reaches every
/// district plot on or beside Coast — the City Center and each wonder's plot
/// included. The host's culture ledger on live run civvis-20260816T155856Z read
/// "+2 from City Center" in Rome and "+2 from Wonder" in Mediolanum beside the
/// specialty districts the model already paid.
#[cfg(any())]
fn a_nazca_line_pays_each_neighbour_every_term_exactly_once() {
    // GameplayDB ImprovementModifiers for IMPROVEMENT_NAZCA_LINE: FAITH,
    // FAITH_RESOURCE, FOOD_DESERT_CIVIL_SERVICE and
    // PRODUCTION_FLAT_MASS_PRODUCTION, each Amount 1.
    let (mut game, cities) = game_with_capitals(1, 89_131);
    let city = cities[0];
    let target = owned_non_center_site(&game, city);
    let line = game
        .nbrs(target)
        .into_iter()
        .find(|position| {
            game.cities[&city].owned_tiles.contains(position) && *position != game.cities[&city].pos
        })
        .expect("the capital ring contains adjacent owned sites");
    prepare_improvement_site(&mut game, target, "desert", false);
    prepare_improvement_site(&mut game, line, "desert", false);
    game.map.tiles.get_mut(&target).unwrap().resource = Some(crate::name!("stone"));
    game.players[0].civics.insert(crate::name!("civil_service"));
    game.players[0]
        .techs
        .insert(crate::name!("mass_production"));
    let bare = game.player_tile_yields(0, target, &game.map.tiles[&target]);
    game.map.tiles.get_mut(&line).unwrap().improvement = Some(crate::name!("nazca_line"));
    let paid = game.player_tile_yields(0, target, &game.map.tiles[&target]);
    assert_close(paid.faith, bare.faith + 2.0);
    assert_close(paid.food, bare.food + 1.0);
    assert_close(paid.production, bare.production + 1.0);
}

#[cfg(any())]
fn only_intact_lines_of_the_working_player_stack_on_an_intact_plot() {
    let (mut game, cities) = game_with_capitals(2, 89_231);
    let pos = (0, 9);
    let neighbors = game.nbrs(pos);
    assert_eq!(neighbors.len(), 6);
    prepare_improvement_site(&mut game, pos, "desert", false);
    game.map.tiles.get_mut(&pos).unwrap().owner_city = Some(cities[0]);
    for &neighbor in &neighbors {
        prepare_improvement_site(&mut game, neighbor, "desert", false);
    }
    game.players[0].civics.insert(crate::name!("civil_service"));
    game.players[0]
        .techs
        .insert(crate::name!("mass_production"));
    let mut forecast = game.map.tiles[&pos];
    forecast.resource = Some(crate::name!("stone"));
    let mut pillaged = forecast;
    pillaged.pillaged = true;
    let bare = game.player_tile_yields(0, pos, &forecast);
    let damaged = game.player_tile_yields(0, pos, &pillaged);
    let ground = game.ground_tile_yields(pos, &forecast);
    for (i, &neighbor) in neighbors.iter().take(5).enumerate() {
        let line = game.map.tiles.get_mut(&neighbor).unwrap();
        line.improvement = Some(crate::name!("nazca_line"));
        line.owner_city = match i {
            0..=2 => Some(cities[0]),
            3 => Some(cities[1]),
            _ => None,
        };
        line.pillaged = i == 2;
    }
    let paid = game.player_tile_yields(0, pos, &forecast);
    assert_close(paid.faith, bare.faith + 4.0);
    assert_close(paid.food, bare.food + 2.0);
    assert_close(paid.production, bare.production + 2.0);
    assert_eq!(game.player_tile_yields(0, pos, &pillaged), damaged);
    assert_eq!(game.ground_tile_yields(pos, &forecast), ground);
    forecast.flooded = true;
    assert_eq!(
        game.player_tile_yields(0, pos, &forecast),
        Yields::default()
    );
}

#[cfg(any())]
fn ground_features_keep_neighbor_order_at_a_seam_and_after_a_topology_change() {
    use crate::world::Topology;

    let (mut game, _) = game_with_capitals(1, 89_232);
    for topology in [Topology::Cylinder, Topology::Rectangle] {
        game.map.topology = topology;
        for pos in [(0, 9), (0, 0), (13, 17), (-1, 8)] {
            let mut center = game.map.tiles[&(2, 2)];
            center.feature = None;
            center.improvement = None;
            center.resource = None;
            center.district_foundation = None;
            center.flooded = false;
            center.fallout_until = 0;
            center.drought = false;
            center.disaster_faith = 0.125;
            center.disaster_food = 0.25;
            center.disaster_production = 0.5;
            let mut expected = game.rules.worked_tile_yields(&center);
            for (i, &neighbor) in game.nbrs(pos).iter().enumerate() {
                let feature = if i % 2 == 0 {
                    crate::name!("yosemite")
                } else {
                    crate::name!("matterhorn")
                };
                game.map.tiles.get_mut(&neighbor).unwrap().feature = Some(feature);
                expected.add(game.rules.features[feature].adjacent_yields);
            }
            expected.faith += center.disaster_faith;
            expected.food += center.disaster_food;
            expected.production += center.disaster_production;
            assert_eq!(
                game.ground_tile_yields(pos, &center),
                expected,
                "{topology:?} {pos:?}"
            );
        }
    }
}

#[cfg(any())]
fn nan_madol_pays_the_city_center_and_wonder_plots_too() {
    let (mut game, cities) = game_with_capitals(2, 77_101);
    let city = cities[0];
    let center = game.cities[&city].pos;
    // A landlocked capital first: suzerainty alone brings the envoy-tier
    // Culture, and nothing from Nan Madol's own bonus.
    for pos in game.cities[&city].owned_tiles.clone() {
        if game.rules.is_water(&game.map.tiles[&pos]) {
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
        }
    }
    let minor = add_city_state(&mut game, "Nan Madol");
    make_suzerain(&mut game, 0, minor);
    let before = game.city_yields(city).culture;
    // Now put the sea beside the centre and beside one owned plot that will
    // hold a wonder.
    let coast_pos = game.nbrs(center)[0];
    let wonder_pos = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| {
            *pos != center
                && *pos != coast_pos
                && game.map.tiles[pos].district.is_none()
                && game.nbrs(*pos).contains(&coast_pos)
        })
        .expect("a land plot beside the new coast");
    let sea = game.map.tiles.get_mut(&coast_pos).unwrap();
    sea.terrain = crate::name!("coast");
    sea.feature = None;
    sea.resource = None;
    sea.improvement = None;
    let with_center = game.city_yields(city).culture;
    assert!(
        (with_center - before - 2.0).abs() < 1e-9,
        "the coastal City Center is a district plot: {before} -> {with_center}"
    );
    // A wonder with no Culture and no Amenity of its own, so the only Culture
    // that moves is Nan Madol's. It pays from the day the wonder is begun: 1,393 readings
    // of cities with an unfinished one on the coast show 2 for each, and none shows less.
    let library = crate::name!("great_library");
    let tile = game.map.tiles.get_mut(&wonder_pos).unwrap();
    tile.wonder_foundation = Some(library);
    game.board_written();
    let begun = game.city_yields(city).culture;
    assert!(
        (begun - with_center - 2.0).abs() < 1e-9,
        "the wonder begun by the sea pays Nan Madol's 2: {with_center} -> {begun}"
    );
    let tile = game.map.tiles.get_mut(&wonder_pos).unwrap();
    tile.wonder_foundation = None;
    tile.wonder = Some(library);
    let wonders = &mut game.cities.get_mut(&city).unwrap().wonders;
    wonders.insert(library, wonder_pos);
    game.board_written();
    let with_wonder = game.city_yields(city).culture;
    assert!(
        (with_wonder - begun).abs() < 1e-9,
        "and no more once it stands: {begun} -> {with_wonder}"
    );
}

/// Merchant Confederation's Gold per Envoy and Raj's yields per tributary are
/// player-level income (`..._PER_USED_INFLUENCE_TOKEN`, `..._PER_TRIBUTARY`),
/// banked with the founder-belief income and reported beside the city sum —
/// never inside the Palace city, whose host ledger carried none of the 27
/// Envoys' Gold on live run civvis-20260816T155856Z.
#[cfg(any())]
fn envoy_and_tributary_policy_income_is_the_players_not_the_capitals() {
    let (mut game, cities) = game_with_capitals(2, 77_102);
    let capital = cities[0];
    let minor = add_city_state(&mut game, "Nan Madol");
    let second = add_city_state(&mut game, "Muscat");
    game.players[0].envoys.push((minor, 5));
    game.players[0].envoys.push((second, 2));
    let quiet_city = game.city_yields(capital);
    let quiet_player = game.player_policy_yields(0);
    game.players[0]
        .policies
        .insert(crate::name!("merchant_confederation"));
    assert!((game.player_policy_yields(0).gold - quiet_player.gold - 7.0).abs() < 1e-9);
    assert!(
        (game.city_yields(capital).gold - quiet_city.gold).abs() < 1e-9,
        "not in the capital"
    );
    make_suzerain(&mut game, 0, minor);
    make_suzerain(&mut game, 0, second);
    let before_raj = game.player_policy_yields(0);
    game.players[0].policies.insert(crate::name!("raj"));
    let with_raj = game.player_policy_yields(0);
    assert!(
        (with_raj.science - before_raj.science - 4.0).abs() < 1e-9,
        "two tributaries at 2 each"
    );
    assert!((with_raj.gold - before_raj.gold - 4.0).abs() < 1e-9);
    // And the per-turn extras every reader adds carry it.
    assert!((game.player_yield_extras(0).science - with_raj.science).abs() < 1e-9);
}

/// The game keeps Nan Madol's change to a district apart from its adjacency (`4e4288`),
/// so whatever pays the adjacency again as Tourism leaves its Culture out.
#[cfg(any())]
fn nan_madol_s_culture_is_no_part_of_a_district_s_adjacency() {
    let (mut game, cities) = game_with_capitals(2, 77_102);
    let campus = crate::name!("campus");
    let site = crate::game::install_test_district(&mut game, cities[0], "campus");
    let shore = (game.nbrs(site).into_iter())
        .find(|pos| *pos != game.cities[&cities[0]].pos)
        .unwrap();
    let tile = game.map.tiles.get_mut(&shore).unwrap();
    tile.terrain = crate::name!("coast");
    tile.feature = None;
    let read = |game: &Game| {
        let city = &game.cities[&cities[0]];
        (
            game.district_yields_for_city(city, campus, site, None)
                .culture,
            game.district_adjacency_for_city(city, campus, site),
        )
    };
    let (culture, beside) = read(&game);
    let minor = add_city_state(&mut game, "Nan Madol");
    make_suzerain(&mut game, 0, minor);
    assert_eq!(read(&game), (culture + 2.0, beside));
}

/// `ROYAL_NAVY_DOCKYARD_GOLD_FROM_FOREIGN_CONTINENT` changes the district's base, which
/// a card's percentage takes together with the adjacency.
#[cfg(any())]
fn a_card_for_harbors_pays_the_dockyard_s_gold_abroad_twice() {
    let (mut game, cities) = game_with_capitals(2, 77_102);
    game.players[0].civ = "England".to_string();
    let home = game.cities[&cities[0]].pos;
    let far = (game.map.tiles.iter())
        .find(|(pos, tile)| {
            tile.owner_city.is_none()
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.wdist(home, **pos) >= 4
        })
        .map(|(pos, _)| *pos)
        .unwrap();
    let city = game.found_city_for(0, far, None);
    let dockyard = crate::name!("royal_navy_dockyard");
    let site = crate::game::install_test_district(&mut game, city, "royal_navy_dockyard");
    let continent = game.map.tiles[&home].continent;
    let gold = |game: &mut Game, at: Option<usize>| {
        game.map.tiles.get_mut(&far).unwrap().continent = at;
        game.district_yields_for_city(&game.cities[&city], dockyard, site, None)
            .gold
    };
    let near = gold(&mut game, continent);
    let abroad = continent.map(|it| it + 1);
    assert_eq!(gold(&mut game, abroad), near + 2.0);
    game.players[0]
        .policies
        .insert(crate::name!("naval_infrastructure"));
    assert_eq!(gold(&mut game, continent), 2.0 * near);
    assert_eq!(gold(&mut game, abroad), 2.0 * (near + 2.0));
}

#[cfg(any())]
fn wolin_pays_the_great_person_of_the_killers_own_class() {
    // `ABILITY_WOLIN_LAND_UNITS` and `ABILITY_WOLIN_NAVAL_UNITS` hang the
    // points on the unit that made the kill, 25% of the victim's strength.
    let (mut game, cities) = game_with_capitals(2, 89_120);
    let minor = add_city_state(&mut game, "Wolin");
    make_suzerain(&mut game, 0, minor);
    let id = game.spawn_test_unit("warrior", 1, game.cities[&cities[1]].pos);
    let warrior = game.units[&id].clone();
    let mut galley = warrior.clone();
    galley.kind = crate::name!("galley");
    let points = |game: &Game, kind: &str| game.players[0].gpp.get(kind).copied().unwrap_or(0.0);

    // A land unit that sinks a ship earns General points.
    game.record_kill(0, Some("warrior"), &galley);
    let paid = |game: &Game, strength: f64| game.one_time_yield((strength * 0.25).floor());
    assert_close(
        points(&game, "general"),
        paid(&game, game.rules.units["galley"].strength),
    );
    assert_close(points(&game, "admiral"), 0.0);

    // And a ship that kills a land unit earns Admiral points.
    game.players[0].gpp.clear();
    game.record_kill(0, Some("galley"), &warrior);
    assert_close(
        points(&game, "admiral"),
        paid(&game, game.rules.units["warrior"].strength),
    );
    assert_close(points(&game, "general"), 0.0);

    // Logged on Online: a Cuirassier paid 8 and a Corps of them 9, a Corps of
    // Ironclads 10 and one of Crossbowmen 5.
    game.game_speed = GameSpeed::Online;
    for (kind, formation, points_paid) in [
        ("cuirassier", 0, 8.0),
        ("cuirassier", 1, 9.0),
        ("ironclad", 1, 10.0),
        ("crossbowman", 1, 5.0),
    ] {
        game.players[0].gpp.clear();
        let mut killed = warrior.clone();
        killed.kind = Name::new(kind);
        killed.formation = formation;
        game.record_kill(0, Some("warrior"), &killed);
        assert_close(points(&game, "general"), points_paid);
    }

    // Aircraft, carriers and the Giant Death Robot are on neither list.
    game.players[0].gpp.clear();
    for killer in ["biplane", "aircraft_carrier", "giant_death_robot"] {
        game.record_kill(0, Some(killer), &warrior);
    }
    assert_close(points(&game, "general"), 0.0);
    assert_close(points(&game, "admiral"), 0.0);
}

#[cfg(any())]
fn bandar_brunei_pays_again_for_the_owners_foreign_trading_posts() {
    // `MINOR_CIV_JAKARTA_TRADING_POST_BONUS`: 1 Gold per post in a foreign
    // city on the route, on top of the shipped `TRADING_POST_GOLD_IN_FOREIGN_CITY`.
    let (mut game, cities) = game_with_capitals(3, 89_121);
    let minor = add_city_state(&mut game, "Bandar Brunei");
    let post = format!("trading_post_city:{}", cities[1]);

    // Someone else's post in the destination pays this route nothing.
    game.players[2].counters.insert(post.clone(), 1);
    make_suzerain(&mut game, 0, minor);
    assert_close(game.trading_post_route_gold(0, cities[0], cities[1]), 0.0);

    // The owner's own post pays the base Gold and Brunei's again.
    game.players[0].counters.insert(post, 1);
    assert_close(game.trading_post_route_gold(0, cities[0], cities[1]), 2.0);

    // Without the Suzerain bonus only the base Gold is left.
    game.players[minor].civ = "Hattusa".to_string();
    assert_close(game.trading_post_route_gold(0, cities[0], cities[1]), 1.0);
}

/// The two places a city-state's type is read ask a cheaper question first:
/// the Suzerain count asks who the Suzerain is, and the Envoy yields ask how
/// many Envoys the seat has there. Each must answer what it answered when
/// the type was read first, for every seat, type and city, with Envoys at
/// none, some and all of the city-states, a war, and a dead city-state.
#[cfg(any())]
fn a_city_state_type_read_after_the_cheaper_test_answers_the_same() {
    const KINDS: [&str; 7] = [
        "scientific",
        "cultural",
        "religious",
        "trade",
        "militaristic",
        "industrial",
        "no-such-type",
    ];
    let (mut game, cities) = game_with_capitals(3, 89_021);
    let states: Vec<usize> = [
        "Hattusa",
        "Geneva",
        "Mohenjo-Daro",
        "Yerevan",
        "Zanzibar",
        "Kabul",
        "Auckland",
        "A city-state the ruleset has never heard of",
    ]
    .into_iter()
    .map(|name| add_city_state(&mut game, name))
    .collect();
    for city in &cities {
        install_district(&mut game, *city, "campus");
        install_district(&mut game, *city, "diplomatic_quarter");
        game.cities.get_mut(city).unwrap().buildings.extend(
            ["library", "university", "consulate", "chancery", "monument"]
                .into_iter()
                .map(Name::new),
        );
    }
    let mut compared = 0;
    let mut suzerainties = 0;
    let mut paying = 0;
    let mut check = |game: &Game, label: &str| {
        for pid in 0..3 {
            for kind in KINDS {
                let count = game.suzerain_type_count(pid, kind);
                assert_eq!(
                    count,
                    game.suzerain_type_count_reading_the_type_first(pid, kind),
                    "{label}: seat {pid}, {kind}"
                );
                suzerainties += count;
            }
            for city in &cities {
                let city = &game.cities[city];
                let yields = game.envoy_yields(pid, city);
                // Bit for bit, so a zero that changed its sign would show:
                // `Yields` itself compares with `==`, which calls -0.0 and
                // 0.0 equal.
                let bits = |yields: Yields| {
                    [
                        yields.food,
                        yields.production,
                        yields.gold,
                        yields.science,
                        yields.culture,
                        yields.faith,
                    ]
                    .map(f64::to_bits)
                };
                assert_eq!(
                    bits(yields),
                    bits(game.envoy_yields_reading_every_type(pid, city)),
                    "{label}: seat {pid}, city {}",
                    city.id
                );
                paying += usize::from(yields.total() > 0.0);
                compared += 1;
            }
        }
    };

    check(&game, "no Envoys anywhere");
    // Seat 0 is Suzerain of one of each type and of the unknown one; seat 1
    // has Envoys short of a Suzerainty; seat 2 ties seat 0 at two of them.
    for (at, state) in states.iter().enumerate() {
        make_suzerain(&mut game, 0, *state);
        game.players[1].envoys.push((*state, 1 + at as i64 % 2));
    }
    game.players[2].envoys = vec![(states[0], 3), (states[4], 6)];
    check(&game, "Envoys placed");
    game.players[0]
        .envoys
        .retain(|(state, _)| *state != states[1] && *state != states[2]);
    game.players[0].envoys.push((states[1], 0));
    game.players[0].envoys.push((states[2], -2));
    check(&game, "a count of zero and a count below it");
    game.at_war.insert(pair(0, states[3]));
    game.at_war.insert(pair(1, states[4]));
    assert!(game.is_at_war(0, states[3]) && game.is_at_war(states[4], 1));
    check(&game, "at war with two of them");
    game.players[states[5]].alive = false;
    game.players[states[6]].is_barbarian = true;
    check(&game, "one dead, one not a city-state");
    for city in &cities {
        game.cities.get_mut(city).unwrap().queue = vec![Item::Unit {
            unit: crate::name!("warrior"),
        }];
    }
    check(&game, "a unit at the head of every queue");

    assert_eq!(compared, 6 * 3 * 3);
    assert!(suzerainties > 0, "no Suzerainty was ever counted");
    assert!(paying > 0, "no Envoy ever paid");
}

/// 158 of 158 live city-turns with a resource under the City Center left it
/// out of Johannesburg's count, 2026-12-24.
#[cfg(any())]
fn johannesburg_counts_improved_resources_and_not_the_one_under_the_city() {
    let (mut game, cities) = game_with_capitals(1, 89_011);
    let city = cities[0];
    let center = game.cities[&city].pos;
    let owned: Vec<Pos> = game.cities[&city].owned_tiles.to_vec();
    for at in &owned {
        let tile = game.map.tiles.get_mut(at).unwrap();
        tile.resource = None;
        tile.improvement = None;
    }
    let minor = add_city_state(&mut game, "Johannesburg");
    let paid = |game: &Game| {
        let mut suzerain = game.clone();
        make_suzerain(&mut suzerain, 0, minor);
        suzerain.city_yields(city).production - game.city_yields(city).production
    };
    let none = paid(&game);
    game.map.tiles.get_mut(&center).unwrap().resource = Some(crate::name!("wheat"));
    assert_eq!(paid(&game), none);
    let field = owned.into_iter().find(|at| *at != center).unwrap();
    let tile = game.map.tiles.get_mut(&field).unwrap();
    tile.resource = Some(crate::name!("wheat"));
    tile.improvement = Some(crate::name!("farm"));
    assert_eq!(paid(&game), none + 1.0);
}

#[cfg(any())]
fn sovereignty_silences_every_cultural_city_state_but_vilnius() {
    let (mut game, _) = game_with_capitals(2, 89_122);
    let minor = add_city_state(&mut game, "Kumasi");
    make_suzerain(&mut game, 0, minor);
    game.active_congress_effects.push(CongressEffect {
        resolution: "sovereignty".to_string(),
        outcome: "B".to_string(),
        target: "cultural".to_string(),
        expires: game.turn + 1,
    });
    assert_eq!(game.cs_type("Kumasi"), game.cs_type("Vilnius"));
    assert!(!game.grants_city_state_unique_bonus(0, "Kumasi"));
    game.players[minor].civ = "Vilnius".to_string();
    assert!(
        game.grants_city_state_unique_bonus(0, "Vilnius"),
        "its rows never ask whether the bonus is switched on"
    );
}

#[cfg(any())]
fn hunza_counts_the_tiles_of_the_way_and_not_the_line() {
    let (mut game, cities) = game_with_capitals(2, 89_123);
    let minor = add_city_state(&mut game, "Hattusa");
    make_suzerain(&mut game, 0, minor);
    let (origin, dest) = (cities[0], cities[1]);
    let route = TradeRoute {
        owner: 0,
        origin,
        dest,
        ends: game.turn + 20,
    };
    game.routes.push(route.clone());
    let there = game.cities[&dest].pos;
    let mut added = |steps: usize| {
        game.route_ways = vec![RouteWay {
            origin,
            dest,
            share: 0,
            tiles: vec![there; steps],
        }];
        game.players[minor].civ = "Hattusa".to_string();
        let without = game.whole_route_yields(&route).gold;
        game.players[minor].civ = "Hunza".to_string();
        game.whole_route_yields(&route).gold - without
    };
    // The tile the route starts on is one of the five.
    assert_close(added(3), 0.0);
    assert_close(added(4), 1.0);
    assert_close(added(8), 1.0);
    assert_close(added(9), 2.0);
}

#[cfg(any())]
fn ayutthaya_pays_a_tenth_of_the_price_as_it_is_asked() {
    let (mut game, _) = game_with_capitals(1, 89_124);
    let minor = add_city_state(&mut game, "Ayutthaya");
    make_suzerain(&mut game, 0, minor);
    game.game_speed = GameSpeed::Online;
    let before = game.players[0].civic_overflow;
    // 65 at Standard speed, 32 on Online.
    game.note_building_completed_moments(0, "granary");
    assert_close(game.players[0].civic_overflow - before, 3.2);
}

/// Two more cities for `player`, near `home`.
pub(super) fn two_cities_near(game: &mut Game, player: usize, home: Pos) -> Vec<u32> {
    let mut near = Vec::new();
    for _ in 0..2 {
        let site = game
            .wdisk(home, 9)
            .into_iter()
            .find(|&position| {
                game.map.get(position).is_some_and(|tile| {
                    tile.owner_city.is_none()
                        && game.rules.is_passable(tile)
                        && !game.rules.is_water(tile)
                }) && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, position) >= 4)
            })
            .expect("room for two more cities near the capital");
        near.push(game.found_city_for(player, site, None));
    }
    near
}

/// `citizens` of `city`, all of them of `religion`.
pub(super) fn convert_whole(game: &mut Game, city: u32, religion: &str, citizens: i32) {
    let city = game.cities.get_mut(&city).unwrap();
    city.pressure = BTreeMap::from([(religion.to_string(), 1_000.0)]);
    city.pop = citizens;
}

#[cfg(any())]
fn vatican_city_spreads_the_faith_of_most_of_the_empire() {
    let (mut game, cities) = game_with_capitals(2, 89_125);
    let home = game.cities[&cities[0]].pos;
    let minor = add_city_state(&mut game, "Vatican City");
    make_suzerain(&mut game, 0, minor);
    let near = two_cities_near(&mut game, 0, home);
    convert_whole(&mut game, cities[0], "Theirs", 9);
    for &city in &near {
        convert_whole(&mut game, city, "Ours", 5);
    }
    let held = |game: &Game, city: u32, religion: &str| {
        let pressure = &game.cities[&city].pressure;
        pressure.get(religion).copied().unwrap_or(0.0)
    };

    // The largest city follows another faith than the other two.
    let mut spread = game.clone();
    spread.vatican_great_person_pressure(0, None);
    assert_close(held(&spread, near[0], "Ours"), 1_400.0);
    assert_close(held(&spread, cities[0], "Ours"), 400.0);
    assert_close(held(&spread, cities[0], "Theirs"), 1_000.0);

    // Without a faith in more than half the cities there is none to spread.
    let mut split = game.clone();
    split.cities.get_mut(&near[1]).unwrap().pressure.clear();
    split.vatican_great_person_pressure(0, None);
    assert_close(held(&split, near[0], "Ours"), 1_000.0);
    assert_close(held(&split, cities[0], "Theirs"), 1_000.0);
}

#[cfg(any())]
fn chinguetti_counts_the_faith_of_most_of_the_empire() {
    let (mut game, cities) = game_with_capitals(2, 89_127);
    let home = game.cities[&cities[0]].pos;
    let minor = add_city_state(&mut game, "Chinguetti");
    make_suzerain(&mut game, 0, minor);
    let near = two_cities_near(&mut game, 0, home);
    convert_whole(&mut game, cities[0], "Theirs", 9);
    for &city in &near {
        convert_whole(&mut game, city, "Ours", 5);
    }
    let paid = |game: &Game, origin: u32| {
        let route = TradeRoute {
            owner: 0,
            origin,
            dest: cities[1],
            ends: game.turn + 20,
        };
        let with = game.clone().whole_route_yields(&route).faith;
        let mut without = game.clone();
        without.players[minor].civ = "Hattusa".to_string();
        with - without.whole_route_yields(&route).faith
    };
    let followers = game.religious_followers_in_city(&game.cities[&near[0]], "Ours");
    assert!(followers > 0.0);
    assert_close(paid(&game, near[0]), followers);
    assert_close(paid(&game, cities[0]), 0.0);

    // The religion you founded comes first.
    game.players[0].religion = Some("Theirs".to_string());
    let theirs = game.religious_followers_in_city(&game.cities[&cities[0]], "Theirs");
    assert_close(paid(&game, near[0]), 0.0);
    assert_close(paid(&game, cities[0]), theirs);
}

#[cfg(any())]
fn two_half_prices_for_a_levy_leave_a_quarter() {
    let (mut game, cities) = game_with_capitals(2, 89_126);
    game.game_speed = GameSpeed::Online;
    game.players[0].civ = "Greece".to_string();
    let minor = add_city_state(&mut game, "Geneva");
    make_suzerain(&mut game, 0, minor);
    let site = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| game.city_at(*pos).is_none() && game.unit_ids_at(*pos).is_empty())
        .unwrap();
    // 250 at Standard speed, 125 on Online.
    let hired = game.spawn_unit("pike_and_shot", minor, site);
    assert_eq!(game.levy_cost(0, minor), Some(125.0));
    game.units.get_mut(&hired).unwrap().formation = 1;
    assert_eq!(game.levy_cost(0, minor), Some(125.0), "a Corps is one unit");

    game.players[0].civ = "Sumeria".to_string();
    assert_eq!(game.levy_cost(0, minor), Some(62.0));
    install_district(&mut game, cities[0], "government_plaza");
    let home = game.cities.get_mut(&cities[0]).unwrap();
    home.buildings.push(crate::name!("foreign_ministry"));
    assert_eq!(game.levy_cost(0, minor), Some(31.0));
}

mod league;
