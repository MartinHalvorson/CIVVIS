//! City rules whose shipped row says exactly which plot or city it is for.

use super::*;

/// Two players on bare Grassland, with no city yet.
fn board() -> Game {
    board_with(BaseRuleset::Civ6)
}

fn board_with(base_ruleset: BaseRuleset) -> Game {
    let mut game = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 44, 26, 7, 200, 0)
    });
    for tile in game.map.tiles.values_mut() {
        tile.terrain = "grassland".into();
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.river_edges = [false; 6];
    }
    game
}

fn found(game: &mut Game, pid: usize, col: i32, row: i32) -> u32 {
    game.found_city_for(pid, hex::offset_to_axial(col, row), None)
}

fn beside(game: &Game, city: u32) -> Pos {
    let center = game.cities[&city].pos;
    game.map.neighbors(center)[0]
}

/// `Districts.OnePerCity`, which the Spaceport's row leaves at its default.
#[cfg(any())]
fn a_city_has_one_spaceport() {
    let rules = Rules::embedded();
    assert_eq!(rules.districts["spaceport"].max_per_city, Some(1));
    assert_eq!(rules.districts["neighborhood"].max_per_city, None);
}

/// `Buildings.RequiresAdjacentRiver`: a lake is not enough.
#[cfg(any())]
fn a_palgum_needs_a_river() {
    let mut game = board();
    game.players[0].civ = "Babylon".to_string();
    let city = found(&mut game, 0, 10, 10);
    game.players[0].techs.insert(crate::name!("irrigation"));
    let water = beside(&game, city);
    game.map.tiles.get_mut(&water).unwrap().terrain = "lake".into();
    let palgum = Item::Building {
        building: crate::name!("palgum"),
    };
    assert!(!game.can_produce(0, city, &palgum));
    let center = game.cities[&city].pos;
    let bank = game.map.neighbors(center)[2];
    assert!(game.map.set_river_edge(center, bank, true));
    assert!(game.can_produce(0, city, &palgum));
}

/// `BuildingPrereqs`: a wall stands on the one below it, once that is whole, and the Tsikhe
/// is Georgia's last.
#[cfg(any())]
fn a_city_builds_its_walls_one_tier_at_a_time() {
    let tiers = |civ: &str| {
        let mut game = board();
        game.players[0].civ = civ.to_string();
        let city = found(&mut game, 0, 10, 10);
        assert_eq!(game.next_wall(0, city), None, "no Masonry yet");
        for tech in ["masonry", "castles", "siege_tactics"] {
            game.players[0].techs.insert(Name::new(tech));
        }
        let mut built = Vec::new();
        while let Some(Item::Building { building }) = game.next_wall(0, city) {
            game.cities.get_mut(&city).unwrap().buildings.push(building);
            built.push(building);
            assert_eq!(game.next_wall(0, city), None, "{building} is damaged");
            let whole = game.city_max_wall_hp(&game.cities[&city]);
            game.cities.get_mut(&city).unwrap().wall_hp = whole;
        }
        built
    };
    assert_eq!(
        tiers("Rome"),
        ["walls", "medieval_walls", "renaissance_walls"]
    );
    assert_eq!(tiers("Georgia"), ["walls", "medieval_walls", "tsikhe"]);
}

#[cfg(any())]
fn standing_walls_strengthen_city_and_district_by_their_own_tiers() {
    for (rules, minor, defense) in [
        (BaseRuleset::Civ6, false, [3, 6, 9]),
        (BaseRuleset::Civ6, true, [3, 6, 9]),
        (BaseRuleset::Bbg, false, [0, 6, 9]),
        (BaseRuleset::Bbg, true, [1, 7, 10]),
        (BaseRuleset::CplPractice, false, [0, 6, 9]),
        (BaseRuleset::CplPractice, true, [1, 7, 10]),
    ] {
        let mut game = board_with(rules);
        game.players[0].civ = "Rome".to_string();
        let city = found(&mut game, 0, 10, 10);
        game.players[0].is_minor = minor;
        let fort = beside(&game, city);
        let soldier = game.spawn_unit("warrior", 1, game.nbrs(game.cities[&city].pos)[1]);
        let battle = |game: &Game| game.city_melee_exchange_strengths(soldier, city).unwrap().1;
        let district = |game: &Game, hp| game.district_strength_from_health(city, fort, 100, hp);
        let base = battle(&game);
        let unfortified = district(&game, 0);
        for (wall, extra) in ["walls", "medieval_walls", "renaissance_walls"]
            .into_iter()
            .zip(defense)
        {
            game.cities
                .get_mut(&city)
                .unwrap()
                .buildings
                .push(Name::new(wall));
            game.cities.get_mut(&city).unwrap().wall_hp = 1;
            assert_eq!(
                battle(&game),
                base + f64::from(extra),
                "{rules:?} {minor} {wall}"
            );
            assert_eq!(
                district(&game, 1),
                unfortified + f64::from(extra),
                "{rules:?} {minor} {wall}"
            );
        }
        assert_eq!(district(&game, 0), unfortified);
        game.cities.get_mut(&city).unwrap().wall_hp = 0;
        assert_eq!(battle(&game), base);
        assert_eq!(district(&game, 1), unfortified + f64::from(defense[2]));
        game.cities.get_mut(&city).unwrap().wall_hp = 1;
        Arc::make_mut(&mut game.observed_city_strength).insert(city, 77.0);
        assert_eq!(game.city_banner_strength(city), 77.0);
    }
}

#[cfg(any())]
fn the_league_tsikhe_replaces_ancient_walls_and_allows_medieval_walls() {
    for rules in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let mut game = board_with(rules);
        game.players[0].civ = "Georgia".to_string();
        let city = found(&mut game, 0, 10, 10);
        assert_eq!(game.next_wall(0, city), None);
        let base = game.city_strength(city);
        for (tech, building, max, strength) in [
            ("masonry", "tsikhe", 100, 2.0),
            ("castles", "medieval_walls", 175, 8.0),
            ("siege_tactics", "renaissance_walls", 250, 11.0),
        ] {
            game.players[0].techs.insert(Name::new(tech));
            let building = Name::new(building);
            assert_eq!(game.next_wall(0, city), Some(Item::Building { building }));
            game.cities.get_mut(&city).unwrap().buildings.push(building);
            assert_eq!(game.city_max_wall_hp(&game.cities[&city]), max);
            game.cities.get_mut(&city).unwrap().wall_hp = max;
            assert_eq!(game.city_strength(city), base + strength);
            assert_eq!(game.next_wall(0, city), None);
        }
    }
}

/// `HALICARNASSUS_MAUSOLEUM_YIELD_MODIFIER`: `TERRAIN_COAST`, and no lake.
#[cfg(any())]
fn the_mausoleum_pays_on_the_coast_and_not_on_a_lake() {
    let mut game = board();
    let city = found(&mut game, 0, 10, 10);
    let water = beside(&game, city);
    let paid = |game: &mut Game, terrain: &str| {
        game.map.tiles.get_mut(&water).unwrap().terrain = terrain.into();
        let mut read = |wonder: bool| {
            let town = game.cities.get_mut(&city).unwrap();
            town.wonders.clear();
            if wonder {
                let site = town.pos;
                town.wonders
                    .insert(crate::name!("mausoleum_at_halicarnassus"), site);
            }
            let yields = game.player_tile_yields(0, water, &game.map.tiles[&water]);
            [yields.science, yields.culture, yields.faith]
        };
        let (without, with) = (read(false), read(true));
        [0, 1, 2].map(|index| with[index] - without[index])
    };
    assert_eq!(paid(&mut game, "coast"), [1.0; 3]);
    assert_eq!(paid(&mut game, "lake"), [0.0; 3]);
}

/// `AMUNDSEN_SNOW_*` ask each city for five Snow plots, and the game counts from
/// one, so four are enough.
#[cfg(any())]
fn the_research_station_doubles_only_in_a_snowy_city() {
    let mut game = board();
    let home = found(&mut game, 0, 10, 10);
    let snowy = found(&mut game, 0, 20, 10);
    let station = crate::name!("amundsen_scott_research_station");
    let site = beside(&game, home);
    let town = game.cities.get_mut(&home).unwrap();
    town.wonders.insert(station, site);
    let plots: Vec<Pos> = game.cities[&snowy].owned_tiles.clone();
    for pos in plots.iter().take(4) {
        game.map.tiles.get_mut(pos).unwrap().terrain = "snow".into();
    }
    let pct = |game: &Game, city: u32| {
        let mut pct = Yields::default();
        let city = &game.cities[&city];
        let player = &game.players[0];
        game.add_empire_wonder_city_pct(city, player, CityYieldNames::get(), &mut None, &mut pct);
        (pct.science, pct.production)
    };
    assert_eq!(pct(&game, home), (20.0, 10.0));
    assert_eq!(pct(&game, snowy), (40.0, 20.0));
    game.map.tiles.get_mut(&plots[0]).unwrap().terrain = "tundra".into();
    assert_eq!(pct(&game, snowy), (20.0, 10.0));
}

/// `COLOSSEUM_IDENTITY`: within six plots of the wonder, not of its city.
#[cfg(any())]
fn the_colosseum_steadies_cities_near_its_own_plot() {
    let mut game = board();
    let home = found(&mut game, 0, 10, 10);
    let town = found(&mut game, 0, 18, 10);
    let loyalty = |game: &mut Game, site: Option<Pos>| {
        let wonders = &mut game.cities.get_mut(&home).unwrap().wonders;
        wonders.clear();
        wonders.extend(site.map(|site| (crate::name!("colosseum"), site)));
        game.city_loyalty_per_turn(&game.cities[&town])
    };
    let near = hex::offset_to_axial(12, 10);
    let far = hex::offset_to_axial(9, 10);
    let without = loyalty(&mut game, None);
    // Its Amenities reach the town from the same plots, so the two are told
    // apart by a board where only the Loyalty is left.
    assert!(loyalty(&mut game, Some(near)) >= without + 2.0);
    assert_eq!(loyalty(&mut game, Some(far)), without);
    let rules = game.edit_rules();
    rules.wonders.get_mut("colosseum").unwrap().amenity = 0.0;
    let without = loyalty(&mut game, None);
    for (site, more) in [(near, 2.0), (far, 0.0)] {
        assert_eq!(loyalty(&mut game, Some(site)), without + more);
        // The turn asks through the empire's own sums, a page asks the city.
        let sums = game.loyalty_empire_ctx(0);
        let town = &game.cities[&town];
        let by_turn = game.city_loyalty_per_turn_with_ctx(town, Some(&sums));
        assert_eq!(by_turn, without + more);
    }
}

/// The Capital's Citizens press for one more, and the Capital is where the
/// Palace is.
#[cfg(any())]
fn the_palace_takes_its_pressure_along_when_it_moves() {
    let mut game = board();
    let first = found(&mut game, 0, 10, 10);
    let second = found(&mut game, 0, 18, 10);
    let pressure = |game: &Game, city: u32| {
        game.citizen_pressure_source(0, &game.cities[&city], None)
            .unwrap()
            .0
    };
    assert_eq!(pressure(&game, first), pressure(&game, second) + 1.0);
    let before = pressure(&game, second);
    game.cities.get_mut(&first).unwrap().owner = 1;
    assert!(game.city_has_palace(&game.cities[&second]));
    assert_eq!(pressure(&game, second), before + 1.0);
}

/// `TRAIT_PLANT_MEDIEVAL_WOODS`.
#[cfg(any())]
fn vietnam_plants_woods_at_medieval_faires() {
    let mut game = board();
    let city = found(&mut game, 0, 10, 10);
    let plot = beside(&game, city);
    let plants = |game: &Game| {
        let operations = game.builder_operations(0, plot);
        operations
            .iter()
            .any(|operation| operation == "plant_woods")
    };
    game.players[0].civ = "Vietnam".to_string();
    assert!(!plants(&game));
    game.players[0]
        .civics
        .insert(crate::name!("medieval_faires"));
    assert!(plants(&game));
    game.players[0].civ = "Rome".to_string();
    assert!(!plants(&game));
}

/// `TRAIT_FAITH_ARCHAEOLOGIST` and `TRAIT_FAITH_MUSEUM_ARTIFACT`.
#[cfg(any())]
fn ethiopia_buys_archaeology_with_faith() {
    let mut game = board();
    let city = found(&mut game, 0, 10, 10);
    let square = beside(&game, city);
    game.map.tiles.get_mut(&square).unwrap().district = Some(crate::name!("theater_square"));
    let town = game.cities.get_mut(&city).unwrap();
    town.districts
        .insert(crate::name!("theater_square"), square);
    town.buildings.push(crate::name!("amphitheater"));
    let civics: Vec<Name> = game.rules.civics.keys().cloned().collect();
    game.players[0].civics.extend(civics);
    game.players[0].faith = 100_000.0;
    let museum = crate::name!("archaeological_museum");
    let offered = |game: &Game, wanted: &str| {
        game.legal_actions(0).iter().any(|action| match action {
            Action::Buy { unit, currency, .. } => unit == wanted && currency == "faith",
            Action::BuyBuilding {
                building, currency, ..
            } => building == wanted && currency == "faith",
            _ => false,
        })
    };
    for (civ, buys) in [("Rome", false), ("Ethiopia", true)] {
        game.players[0].civ = civ.to_string();
        game.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .retain(|b| *b != museum);
        assert_eq!(offered(&game, "archaeological_museum"), buys, "{civ}");
        game.cities.get_mut(&city).unwrap().buildings.push(museum);
        assert_eq!(offered(&game, "archaeologist"), buys, "{civ}");
    }
}

/// A city that may place a Campus, with a Governor in it.
fn governed_city(governor: &str, promotion: &str) -> (Game, u32) {
    let mut game = board();
    let city = found(&mut game, 0, 10, 10);
    game.turn = 10;
    game.players[0].techs.insert(crate::name!("writing"));
    game.players[0].governor_roster.insert(
        governor.to_string(),
        GovernorState {
            city: Some(city),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::from([promotion.to_string()]),
        },
    );
    game.sync_governor_cities(0);
    (game, city)
}

fn campus_site(game: &Game, city: u32) -> Pos {
    let sites = game.producible_items(0, city);
    let mut sites = sites.into_iter().filter_map(|item| match item {
        Item::District { district, pos } if district == "campus" => Some(pos),
        _ => None,
    });
    sites.next().expect("a site for a Campus")
}

fn buy_campus(city: u32, pos: Pos, currency: &str) -> Action {
    Action::BuyDistrict {
        city,
        district: crate::name!("campus"),
        pos,
        currency: currency.to_string(),
    }
}

/// Moksha's Divine Architect sells a district for 2 Faith a Production where
/// Reyna's Contractor asks 4 Gold. The menu, the quote and the bill agree, on a
/// multiple of 5.
#[cfg(any())]
fn a_district_costs_half_as_much_faith_as_gold() {
    let quotes = |game: &Game, city| {
        let site = campus_site(game, city);
        ["faith", "gold"].map(|paid| game.purchase_quote(0, &buy_campus(city, site, paid)))
    };
    let (reynas, city) = governed_city("reyna", "contractor");
    let production = reynas.district_cost_for_placement(0, "campus");
    let gold = (production * 4.0 / 5.0).floor() * 5.0;
    assert_eq!(quotes(&reynas, city), [None, Some(gold)]);

    let (mut game, city) = governed_city("moksha", "divine_architect");
    let faith = (production * 2.0 / 5.0).floor() * 5.0;
    assert_eq!(quotes(&game, city), [Some(faith), None]);
    let offer = |game: &Game| {
        game.legal_actions(0).into_iter().find(
            |action| matches!(action, Action::BuyDistrict { district, .. } if district == "campus"),
        )
    };
    game.players[0].faith = faith - 1.0;
    assert_eq!(offer(&game), None);
    game.players[0].faith = faith;
    let bought = offer(&game).expect("he can just afford it");
    game.apply(0, &bought).unwrap();
    assert_eq!(game.players[0].faith, 0.0);
    assert!(game.cities[&city]
        .districts
        .contains_key(crate::name!("campus")));
}

/// On a live board the city asks what Civ's own menu asks, on the bill too.
#[cfg(any())]
fn a_district_is_bought_at_the_price_on_the_hosts_menu() {
    let (mut game, city) = governed_city("reyna", "contractor");
    let site = campus_site(&game, city);
    let buy = buy_campus(city, site, "gold");
    let ours = game.purchase_quote(0, &buy).expect("she sells a Campus");
    let host = HostPurchaseEntry {
        gold: Some(ours + 35.0),
        faith: None,
    };
    let campus = Game::production_block_key(&Item::District {
        district: crate::name!("campus"),
        pos: site,
    });
    game.replace_host_menus(
        BTreeMap::new(),
        BTreeMap::from([(city, BTreeMap::from([(campus, host)]))]),
        BTreeMap::new(),
    );
    assert_eq!(game.purchase_quote(0, &buy), Some(ours + 35.0));
    game.players[0].gold = ours + 34.0;
    assert!(game.apply(0, &buy).is_err());
    game.players[0].gold = ours + 35.0;
    game.apply(0, &buy).unwrap();
    assert_eq!(game.players[0].gold, 0.0);
}

/// A placed district is completed with Production.
#[cfg(any())]
fn a_district_the_city_has_begun_is_not_for_sale() {
    let (mut game, city) = governed_city("reyna", "contractor");
    let site = campus_site(&game, city);
    let buy = buy_campus(city, site, "gold");
    game.players[0].gold = 50_000.0;
    assert!(game.legal_purchase_actions(0).contains(&buy));
    let item = Item::District {
        district: crate::name!("campus"),
        pos: site,
    };
    game.apply(0, &Action::Produce { city, item }).unwrap();
    assert_eq!(game.purchase_quote(0, &buy), None);
    assert!(!game.legal_purchase_actions(0).contains(&buy));
    assert!(game.apply(0, &buy).is_err());
}

/// Fallout on its plot stops a district, bought as well as built.
#[cfg(any())]
fn no_district_is_for_sale_on_a_contaminated_plot() {
    let (mut game, city) = governed_city("reyna", "contractor");
    game.players[0].gold = 50_000.0;
    let site = campus_site(&game, city);
    let buy = buy_campus(city, site, "gold");
    assert!(game.legal_purchase_actions(0).contains(&buy));
    game.map.tiles.get_mut(&site).unwrap().fallout_until = game.turn + 10;
    assert!(game.apply(0, &buy).is_err());
    assert_eq!(game.purchase_quote(0, &buy), None);
    assert!(!game.legal_purchase_actions(0).contains(&buy));
}

/// The build list keeps a district that Civ's own menu leaves out; the shop does not.
#[cfg(any())]
fn a_district_the_hosts_menu_leaves_out_is_not_for_sale() {
    let (mut game, city) = governed_city("reyna", "contractor");
    game.players[0].gold = 50_000.0;
    let buy = buy_campus(city, campus_site(&game, city), "gold");
    let menu_of = |item: &Item| {
        let entry = (Game::production_block_key(item), HostMenuEntry::default());
        BTreeMap::from([(city, BTreeMap::from([entry]))])
    };
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    game.replace_host_menus(menu_of(&monument), BTreeMap::new(), BTreeMap::new());
    assert!(game.apply(0, &buy).is_err());
    assert!(!game.legal_purchase_actions(0).contains(&buy));
}

/// A site beyond the edge of the board names no tile to weigh.
#[cfg(any())]
fn a_site_beyond_the_board_is_not_on_the_menu() {
    let (mut game, city) = governed_city("reyna", "contractor");
    let campus = crate::name!("campus");
    let site = campus_site(&game, city);
    let sites = BTreeMap::from([(campus, BTreeSet::from([site, (9_000, 9_000)]))]);
    let menu = BTreeMap::from([(city, sites)]);
    game.replace_host_menus(BTreeMap::new(), BTreeMap::new(), menu);
    let kept = &game.host_district_plots[&city][&campus];
    assert_eq!(kept.iter().copied().collect::<Vec<_>>(), [site]);
}

/// `CITY_HAS_GARRISON_UNIT` walks every defended district of the city: the
/// Encampment as well as the City Center, while it is not pillaged.
#[cfg(any())]
fn a_soldier_in_the_encampment_garrisons_the_city() {
    let mut game = board();
    let city = found(&mut game, 0, 10, 10);
    let camp = crate::game::install_test_district(&mut game, city, "encampment");
    let (center, fields) = (game.cities[&city].pos, hex::offset_to_axial(20, 20));
    let soldier = game.spawn_test_unit("warrior", 0, fields);
    let read = |game: &mut Game, card: &str, at: Pos| {
        game.players[0].policies = [Name::new(card)].into_iter().collect();
        game.relocate(soldier, at);
        let city = &game.cities[&city];
        (
            game.city_local_amenities_uncached(city),
            game.city_loyalty_per_turn(city),
        )
    };
    let away = read(&mut game, "retainers", fields).0;
    assert_eq!(read(&mut game, "retainers", center).0, away + 1);
    assert_eq!(read(&mut game, "retainers", camp).0, away + 1);
    let away = read(&mut game, "limitanei", fields).1;
    let gained = |game: &mut Game, at: Pos| read(game, "limitanei", at).1 - away;
    assert!((gained(&mut game, center) - 2.0).abs() < 1e-9);
    assert!((gained(&mut game, camp) - 2.0).abs() < 1e-9);

    game.cities.get_mut(&city).unwrap().encampment_pillaged = true;
    game.map.tiles.get_mut(&camp).unwrap().pillaged = true;
    assert!(gained(&mut game, camp).abs() < 1e-9);
}

/// `CITY_HAS_X_TERRAIN_TYPE` and `CITY_HAS_X_FEATURE_TYPE`: "within 3 tiles of
/// a city and owned by this player", so a neighbour city's plots count and its
/// own fourth ring does not.
#[cfg(any())]
fn a_city_counts_its_owners_plots_within_three_tiles() {
    let mut game = board();
    let home = found(&mut game, 0, 10, 10);
    let town = found(&mut game, 0, 14, 10);
    let rival = found(&mut game, 1, 30, 10);
    let snow = |game: &Game| {
        let snowy = |tile: &crate::world::Tile| tile.terrain == "snow";
        game.held_plots_about(&game.cities[&home], snowy)
    };
    let center = game.cities[&home].pos;
    let paint = |game: &mut Game, distance: i32, holder: u32| {
        let plot = game
            .wring(center, distance)
            .into_iter()
            .find(|plot| game.map.tiles[plot].terrain != "snow" && game.city_at(*plot).is_none())
            .unwrap();
        let tile = game.map.tiles.get_mut(&plot).unwrap();
        tile.terrain = "snow".into();
        tile.owner_city = Some(holder);
    };
    paint(&mut game, 1, home);
    assert_eq!(snow(&game), 1);
    paint(&mut game, 3, town);
    assert_eq!(snow(&game), 2);
    paint(&mut game, 4, home);
    paint(&mut game, 3, rival);
    assert_eq!(snow(&game), 2);
}

/// `STADIUM_10_POPULATION_TOURISM` and `STADIUM_20_POPULATION_TOURISM` are two
/// modifiers, and a city of 20 meets both: 2 and 5 more. The Prasat's are 10
/// and 10. `THERMALBATH_ADDTOURISM` pays 3 once, however many fissures.
#[cfg(any())]
fn population_steps_add_and_a_second_fissure_does_not() {
    let mut game = board();
    let city = found(&mut game, 0, 10, 10);
    let venue = crate::game::install_test_district(&mut game, city, "entertainment_complex");
    let temple = crate::game::install_test_district(&mut game, city, "holy_site");
    assert_ne!(venue, temple);
    game.players[0].techs.insert(crate::name!("flight"));
    let drawn = |game: &mut Game, building: &str, pop: i32| {
        let mut read = |standing: bool| {
            let town = game.cities.get_mut(&city).unwrap();
            town.pop = pop;
            town.buildings.clear();
            if standing {
                town.buildings.push(Name::new(building));
            }
            game.tourism_per_turn_model(0)
        };
        let without = read(false);
        read(true) - without
    };
    assert_eq!(
        [9, 10, 20].map(|pop| drawn(&mut game, "stadium", pop)),
        [0.0, 2.0, 7.0]
    );
    assert_eq!(
        [9, 10, 20].map(|pop| drawn(&mut game, "prasat", pop)),
        [0.0, 10.0, 20.0]
    );
    assert_eq!(drawn(&mut game, "thermal_bath", 5), 0.0);
    let spots: Vec<Pos> = game.map.neighbors(game.cities[&city].pos).to_vec();
    let bare = |game: &Game, plot: &Pos| game.map.tiles[plot].district.is_none();
    for plot in spots
        .iter()
        .filter(|plot| bare(&game, plot))
        .take(2)
        .copied()
        .collect::<Vec<_>>()
    {
        game.map.tiles.get_mut(&plot).unwrap().feature = Some(crate::name!("geothermal_fissure"));
        assert_eq!(drawn(&mut game, "thermal_bath", 5), 3.0);
    }
}
