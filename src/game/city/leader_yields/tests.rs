use super::*;

/// A capital and, `apart` tiles east of it, a second city, all on dry grass
/// of one continent, played by `civ`.
fn two_cities(civ: &str, apart: i32) -> (Game, u32, u32) {
    let mut g = Game::new_full(1, 40, 24, 86_941, 100, 0, false);
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    let grass: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in grass {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        tile.continent = Some(1);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let home = (8, 12);
    let capital = g.found_city_for(0, home, None);
    let away = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|&pos| pos.1 == home.1 && pos.0 > home.0 && g.wdist(home, pos) == apart)
        .unwrap();
    let second = g.found_city_for(0, away, None);
    g.players[0].civ = civ.to_string();
    (g, capital, second)
}

fn led_by(g: &mut Game, leader: &str) {
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
        .insert(0, leader.to_string());
}

fn percent(g: &Game, row: LeaderYields, cid: u32) -> Yields {
    let mut pct = Yields::default();
    g.add_leader_yield_pct(row, &g.cities[&cid], &mut pct);
    pct
}

fn flat(g: &Game, row: LeaderYields, cid: u32) -> Yields {
    let mut ys = Yields::default();
    g.add_leader_yields(row, &g.cities[&cid], &mut ys);
    ys
}

fn all_six(amount: f64) -> Yields {
    Yields {
        food: amount,
        production: amount,
        gold: amount,
        science: amount,
        culture: amount,
        faith: amount,
    }
}

fn appoint(g: &mut Game, cid: u32, promotions: &[&str]) {
    g.turn = 50;
    g.players[0].governor_roster.insert(
        "pingala".to_string(),
        GovernorState {
            city: Some(cid),
            assigned_turn: 1,
            disabled_until: 0,
            promotions: promotions.iter().map(|name| name.to_string()).collect(),
        },
    );
}

/// `district` finished on the city's tile `slot` places round from the centre.
fn build(g: &mut Game, cid: u32, district: &str, slot: usize) -> Pos {
    let pos = g.nbrs(g.cities[&cid].pos)[slot];
    let name = Name::new(district);
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.owner_city = Some(cid);
    tile.district = Some(name);
    let city = g.cities.get_mut(&cid).unwrap();
    if !city.owned_tiles.contains(&pos) {
        city.owned_tiles.push(pos);
    }
    city.districts.insert(name, pos);
    pos
}

#[cfg(any())]
fn maya_cities_gain_within_six_tiles_of_the_capital_and_lose_beyond() {
    let (g, capital, near) = two_cities("Maya", 6);
    assert_eq!(percent(&g, LeaderYields::Maya, near), all_six(10.0));
    assert_eq!(percent(&g, LeaderYields::Maya, capital), all_six(0.0));
    let (g, _, far) = two_cities("Maya", 7);
    assert_eq!(percent(&g, LeaderYields::Maya, far), all_six(-15.0));
}

#[cfg(any())]
fn nzinga_pays_the_capitals_continent_and_mvemba_pays_nothing() {
    let (mut g, capital, second) = two_cities("Kongo", 6);
    let mvemba = g.city_yields(capital);
    led_by(&mut g, "LEADER_NZINGA_MBANDE");
    assert_eq!(percent(&g, LeaderYields::Nzinga, second), all_six(10.0));
    // Through the whole sum: a tenth of the city's base on every yield.
    let nzinga = g.city_yields(capital);
    assert!(mvemba.food > 0.0 && mvemba.production > 0.0);
    assert!((nzinga.food - 1.1 * mvemba.food).abs() < 1e-9);
    assert!(nzinga.production > mvemba.production && nzinga.science > mvemba.science);

    let away = g.cities[&second].pos;
    g.map.tiles.get_mut(&away).unwrap().continent = Some(2);
    assert_eq!(percent(&g, LeaderYields::Nzinga, second), all_six(-15.0));
    assert_eq!(percent(&g, LeaderYields::Nzinga, capital), all_six(10.0));
}

#[cfg(any())]
fn a_mapuche_governor_pays_more_in_a_city_another_player_founded() {
    let (mut g, _, second) = two_cities("Mapuche", 6);
    assert_eq!(percent(&g, LeaderYields::Mapuche, second), all_six(0.0));
    appoint(&mut g, second, &[]);
    let paid = percent(&g, LeaderYields::Mapuche, second);
    assert_eq!(
        (paid.production, paid.culture, paid.science),
        (5.0, 5.0, 0.0)
    );
    g.cities.get_mut(&second).unwrap().original_owner = 7;
    let paid = percent(&g, LeaderYields::Mapuche, second);
    assert_eq!((paid.production, paid.culture), (15.0, 15.0));
    // On the way, a Governor pays nothing yet.
    g.players[0]
        .governor_roster
        .get_mut("pingala")
        .unwrap()
        .assigned_turn = g.turn;
    assert_eq!(percent(&g, LeaderYields::Mapuche, second), all_six(0.0));
}

#[cfg(any())]
fn seondeok_pays_three_percent_a_title_and_sejong_does_not() {
    let (mut g, _, second) = two_cities("Korea", 6);
    appoint(&mut g, second, &["researcher", "connoisseur"]);
    let paid = percent(&g, LeaderYields::Seondeok, second);
    assert_eq!(
        (paid.science, paid.culture, paid.production),
        (9.0, 9.0, 0.0)
    );
    let row = LeaderYields::of_civ("Korea").unwrap();
    assert_eq!(g.leader_yields(0, row), Some(LeaderYields::Seondeok));
    led_by(&mut g, "LEADER_SEJONG");
    assert_eq!(g.leader_yields(0, row), None);
}

#[cfg(any())]
fn league_mbande_only_rewards_cities_with_a_mbanza() {
    use crate::setup::BaseRuleset;
    for base in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, capital, second) = two_cities("Kongo", 6);
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        let away = g.cities[&second].pos;
        g.map.tiles.get_mut(&away).unwrap().continent = Some(2);
        led_by(&mut g, "LEADER_NZINGA_MBANDE");
        let row = LeaderYields::Nzinga;
        assert!(!g.may_lose_food(0, away));
        assert_eq!(percent(&g, row, second), all_six(0.0));
        assert_eq!(percent(&g, row, capital), all_six(0.0));
        build(&mut g, second, "neighborhood", 0);
        assert_eq!(percent(&g, row, second), all_six(0.0));
        for slot in 1..=2 {
            build(&mut g, second, "mbanza", slot);
            assert_eq!(
                percent(&g, row, second),
                Yields {
                    gold: 15.0,
                    culture: 15.0,
                    ..Yields::default()
                }
            );
        }
        led_by(&mut g, "LEADER_MVEMBA");
        assert_eq!(g.leader_yields(0, row), None);
    }
}

#[cfg(any())]
fn league_seondeok_needs_assignment_for_comfort_and_establishment_for_science() {
    use crate::setup::BaseRuleset;
    for base in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, capital, second) = two_cities("Korea", 6);
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        led_by(&mut g, "LEADER_SEONDEOK");
        let row = LeaderYields::Seondeok;
        assert_eq!(percent(&g, row, second), all_six(0.0));
        g.players[0].civics.insert(crate::name!("feudalism"));
        let titles = g.governor_titles(0);
        g.apply_tree_completion(0, false, "feudalism", true);
        g.apply_tree_completion(0, false, "feudalism", false);
        assert_eq!(g.governor_titles(0), titles + 1);
        assert_eq!(percent(&g, row, second), all_six(-10.0));
        assert_eq!(percent(&g, row, capital), all_six(-10.0));
        g.cities.get_mut(&capital).unwrap().original_owner = 1;
        assert_eq!(percent(&g, row, capital), all_six(0.0));
        assert_eq!(g.leader_amenities(&g.cities[&second]), 0.0);
        build(&mut g, second, "seowon", 1);
        let library = crate::name!("library");
        g.cities.get_mut(&second).unwrap().buildings.push(library);
        let income = |g: &Game| {
            let mut ys = Yields::default();
            g.add_building_yields(&g.cities[&second], &mut ys);
            ys.science
        };
        let science = income(&g);
        assert!(science > 0.0);
        appoint(&mut g, second, &["researcher", "connoisseur"]);
        g.sync_governor_cities(0);
        g.players[0]
            .governor_roster
            .get_mut("pingala")
            .unwrap()
            .assigned_turn = g.turn;
        assert_eq!(percent(&g, row, second), all_six(0.0));
        assert_eq!(g.leader_amenities(&g.cities[&second]), 1.0);
        assert_eq!(income(&g), science);
        g.turn += 10;
        assert!((income(&g) - science * 1.9).abs() < 1e-9);
        assert_eq!(percent(&g, row, second), all_six(0.0));
        g.cities.get_mut(&second).unwrap().pop = 20;
        g.players[0].policies.insert(crate::name!("rationalism"));
        let stacked = income(&g);
        led_by(&mut g, "LEADER_SEJONG");
        assert!(income(&g) > science);
        assert!((stacked - income(&g) - 0.9 * science).abs() < 1e-9);
        assert_eq!(g.leader_amenities(&g.cities[&second]), 0.0);
        assert_eq!(g.leader_yields(0, row), None);
        g.cities
            .get_mut(&second)
            .unwrap()
            .pillaged_buildings
            .insert(library);
        assert_eq!(income(&g), 0.0);
    }
}

#[cfg(any())]
fn only_the_magnificent_suleiman_is_paid_for_a_golden_age() {
    let (mut g, capital, _) = two_cities("Ottomans", 6);
    let row = LeaderYields::of_civ("Ottomans").unwrap();
    assert_eq!(g.leader_yields(0, row), None);
    led_by(&mut g, "LEADER_SULEIMAN_ALT");
    assert_eq!(g.leader_yields(0, row), Some(LeaderYields::Suleiman));
    assert_eq!(percent(&g, row, capital), all_six(0.0));
    g.players[0].age = "golden".to_string();
    let paid = percent(&g, row, capital);
    assert_eq!(
        (paid.science, paid.culture, paid.production),
        (15.0, 15.0, 0.0)
    );
}

#[cfg(any())]
fn khmer_citizens_pray_beside_an_aqueduct_and_eat_the_holy_sites_adjacency() {
    let (mut g, capital, _) = two_cities("Khmer", 6);
    g.cities.get_mut(&capital).unwrap().pop = 7;
    assert_eq!(flat(&g, LeaderYields::Khmer, capital), all_six(0.0));
    build(&mut g, capital, "aqueduct", 0);
    assert_eq!(flat(&g, LeaderYields::Khmer, capital).faith, 7.0);
    let site = build(&mut g, capital, "holy_site", 3);
    for pos in g.nbrs(site) {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        if tile.district.is_none() && pos != g.cities[&capital].pos {
            tile.terrain = crate::name!("mountain");
        }
    }
    let faith = g.district_yields(crate::name!("holy_site"), site).faith;
    assert!(faith >= 3.0, "the fixture's mountains pay {faith}");
    let paid = flat(&g, LeaderYields::Khmer, capital);
    assert_eq!((paid.food, paid.faith, paid.culture), (faith, 7.0, 0.0));
    // Theodora is paid the same adjacency as Culture.
    let paid = flat(&g, LeaderYields::Theodora, capital);
    assert_eq!((paid.culture, paid.food, paid.faith), (faith, 0.0, 0.0));
}

#[cfg(any())]
fn three_improved_stone_pay_ethiopia_nine_faith() {
    let (mut g, capital, _) = two_cities("Ethiopia", 6);
    let center = g.cities[&capital].pos;
    let ring = g.nbrs(center);
    let improve = |g: &mut Game, slot: usize, resource: &str, improvement: Option<&str>| {
        let tile = g.map.tiles.get_mut(&ring[slot]).unwrap();
        tile.owner_city = Some(capital);
        tile.resource = Some(Name::new(resource));
        tile.improvement = improvement.map(Name::new);
        let owned = &mut g.cities.get_mut(&capital).unwrap().owned_tiles;
        if !owned.contains(&ring[slot]) {
            owned.push(ring[slot]);
        }
    };
    for slot in 0..3 {
        improve(&mut g, slot, "stone", Some("quarry"));
    }
    assert_eq!(flat(&g, LeaderYields::Ethiopia, capital).faith, 9.0);
    improve(&mut g, 3, "wheat", Some("farm"));
    improve(&mut g, 4, "wheat", None);
    g.map.tiles.get_mut(&center).unwrap().resource = Some(crate::name!("iron"));
    assert_eq!(flat(&g, LeaderYields::Ethiopia, capital).faith, 10.0);
    g.map.tiles.get_mut(&ring[0]).unwrap().pillaged = true;
    assert_eq!(flat(&g, LeaderYields::Ethiopia, capital).faith, 5.0);
    // An improvement of any sort will do, on a resource its owner can see.
    improve(&mut g, 5, "marble", Some("fort"));
    assert_eq!(flat(&g, LeaderYields::Ethiopia, capital).faith, 6.0);
    improve(&mut g, 5, "uranium", Some("fort"));
    assert_eq!(flat(&g, LeaderYields::Ethiopia, capital).faith, 5.0);
    // The city owns land it cannot work, and that does not count.
    for (tiles_away, faith) in [(3, 6.0), (4, 5.0)] {
        let at = g.wdisk(center, 4).into_iter().find(|at| {
            let owner = g.map.tiles[at].owner_city;
            g.wdist(center, *at) == tiles_away && owner.is_none_or(|owner| owner == capital)
        });
        let mut far = g.clone();
        let tile = far.map.tiles.get_mut(&at.unwrap()).unwrap();
        tile.owner_city = Some(capital);
        tile.district = None;
        tile.resource = Some(crate::name!("marble"));
        tile.improvement = Some(crate::name!("quarry"));
        let owned = &mut far.cities.get_mut(&capital).unwrap().owned_tiles;
        if !owned.contains(&at.unwrap()) {
            owned.push(at.unwrap());
        }
        let paid = flat(&far, LeaderYields::Ethiopia, capital).faith;
        assert_eq!(paid, faith, "{tiles_away} tiles away");
    }
}

#[cfg(any())]
fn menelik_turns_a_hills_citys_finished_faith_into_science_and_culture() {
    let (mut g, capital, _) = two_cities("Ethiopia", 6);
    let center = g.cities[&capital].pos;
    // Two improved Stone, which pay Ethiopia four Faith.
    for pos in g.nbrs(center).into_iter().take(2) {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.owner_city = Some(capital);
        tile.resource = Some(crate::name!("stone"));
        tile.improvement = Some(crate::name!("quarry"));
        let owned = &mut g.cities.get_mut(&capital).unwrap().owned_tiles;
        if !owned.contains(&pos) {
            owned.push(pos);
        }
    }
    let flat_ground = g.city_yields(capital);
    let row = LeaderYields::Ethiopia;
    assert_eq!(
        g.faith_to_science_and_culture(row, &g.cities[&capital], 20.0),
        0.0
    );
    g.map.tiles.get_mut(&center).unwrap().hills = true;
    assert_eq!(
        g.faith_to_science_and_culture(row, &g.cities[&capital], 20.0),
        3.0
    );
    let on_hills = g.city_yields(capital);
    assert!(on_hills.faith > 0.0);
    // The league pays 10%, and on a resource he can see as well.
    let mut league = g.clone();
    let abilities = &mut league.edit_rules().abilities;
    abilities.trait_faith_into_science_hills = 10.0;
    abilities.trait_faith_into_science_resource = 10.0;
    for (hills, resource, share) in [
        (true, None, 2.0),
        (false, Some("wheat"), 2.0),
        (false, Some("uranium"), 0.0),
        (false, None, 0.0),
    ] {
        let tile = league.map.tiles.get_mut(&center).unwrap();
        tile.hills = hills;
        tile.resource = resource.map(crate::name::Name::new);
        let paid = league.faith_to_science_and_culture(row, &league.cities[&capital], 20.0);
        assert_eq!(paid, share, "{resource:?}");
    }
    assert!(on_hills.science > flat_ground.science && on_hills.culture > flat_ground.culture);
}

#[cfg(any())]
fn league_gitarja_unlocks_each_shore_at_sailing_and_doubles_only_districts() {
    use crate::setup::BaseRuleset;
    for base in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, capital, inland) = two_cities("Indonesia", 6);
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        let faith = |g: &Game, id| flat(g, LeaderYields::Gitarja, id).faith;
        let center = g.cities[&capital].pos;
        let lake = g.nbrs(center)[0];
        g.map.tiles.get_mut(&lake).unwrap().terrain = crate::name!("lake");
        let home = g.cities[&inland].pos;
        let campus = build(&mut g, inland, "campus", 0);
        let coast = g
            .nbrs(campus)
            .into_iter()
            .find(|&pos| g.wdist(pos, home) == 2)
            .unwrap();
        g.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
        assert_eq!((faith(&g, capital), faith(&g, inland)), (0.0, 0.0));
        g.players[0].techs.insert(crate::name!("sailing"));
        assert_eq!((faith(&g, capital), faith(&g, inland)), (2.0, 1.0));
        g.players[0].techs.insert(crate::name!("shipbuilding"));
        assert_eq!((faith(&g, capital), faith(&g, inland)), (2.0, 2.0));
        g.map.tiles.get_mut(&campus).unwrap().pillaged = true;
        assert_eq!(faith(&g, inland), 0.0);
        g.map.tiles.get_mut(&campus).unwrap().pillaged = false;
        g.cities
            .get_mut(&inland)
            .unwrap()
            .sunk_land
            .inland
            .push(sunk_land::InlandDistrict {
                pos: campus,
                nan_madol: false,
            });
        assert_eq!(faith(&g, inland), 0.0);
        let shore: Vec<_> = g
            .nbrs(center)
            .into_iter()
            .enumerate()
            .filter(|&(_, pos)| g.wdist(pos, lake) == 1)
            .collect();
        build(&mut g, capital, "aqueduct", shore[0].0);
        assert_eq!(faith(&g, capital), 2.0);
        build(&mut g, capital, "government_plaza", shore[1].0);
        assert_eq!(faith(&g, capital), 4.0);
        led_by(&mut g, "LEADER_TRAJAN");
        assert_eq!(g.leader_yields(0, LeaderYields::Gitarja), None);
    }
}

/// civvis-t12-20261222T200205Z: "+2 from City Center" in Majapahit, Tuban and
/// Jambi, and nothing in the cities off the shore.
#[cfg(any())]
fn gitarjas_city_centers_beside_the_coast_pay_two_faith() {
    let (mut g, capital, _) = two_cities("Indonesia", 6);
    assert_eq!(flat(&g, LeaderYields::Gitarja, capital), all_six(0.0));
    let before = g.city_yields(capital).faith;
    let shore = g.nbrs(g.cities[&capital].pos)[0];
    g.map.tiles.get_mut(&shore).unwrap().terrain = crate::name!("coast");
    assert_eq!(flat(&g, LeaderYields::Gitarja, capital).faith, 2.0);
    assert_eq!(g.city_yields(capital).faith, before + 2.0);
}

/// civvis-t12-20261222T141223Z: Munich's Temple of Artemis and Great Bath each
/// stood beside the City Center and paid 2, and its Stonehenge beside nothing.
#[cfg(any())]
fn ludwigs_wonders_pay_two_culture_for_each_district_beside_them() {
    let (mut g, capital, _) = two_cities("Germany", 6);
    let home = g.cities[&capital].pos;
    let row = LeaderYields::SwanKing;
    let culture = |g: &Game| flat(g, row, capital).culture;
    assert_eq!(g.leader_yields(0, row), None, "Frederick plays by default");
    led_by(&mut g, "LEADER_LUDWIG");
    assert_eq!(g.leader_yields(0, row), Some(row));

    let beside = g.nbrs(home)[0];
    let away = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|&at| g.wdist(home, at) == 3 && g.wdist(beside, at) == 3)
        .unwrap();
    let without = g.city_yields(capital).culture;
    for (name, at, paid) in [("great_bath", beside, 2.0), ("stonehenge", away, 2.0)] {
        let wonders = &mut g.cities.get_mut(&capital).unwrap().wonders;
        wonders.insert(Name::new(name), at);
        assert_eq!(culture(&g), paid, "{name}");
    }
    assert!(g.city_yields(capital).culture >= without + 2.0);

    // A district beside the Wonder counts as the City Center does, pillaged or
    // not: 189 of 195 readings in 62 logged games of his with a pillaged one.
    let site = g
        .nbrs(beside)
        .into_iter()
        .find(|&at| at != home && at != away)
        .unwrap();
    let tile = g.map.tiles.get_mut(&site).unwrap();
    tile.district = Some(crate::name!("campus"));
    tile.owner_city = Some(capital);
    assert_eq!(culture(&g), 4.0);
    g.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert_eq!(culture(&g), 4.0);

    // One that is only begun pays the same: 3,455 of 3,697 readings in 40 of his
    // games with one, and none in which only the finished ones did.
    let great_bath = g.cities.get_mut(&capital).unwrap();
    great_bath.wonders.remove(&crate::name!("great_bath"));
    assert_eq!(culture(&g), 0.0);
    let ground = g.map.tiles.get_mut(&beside).unwrap();
    ground.wonder_foundation = Some(crate::name!("great_bath"));
    ground.owner_city = Some(capital);
    assert!(g.cities[&capital].owned_tiles.contains(&beside));
    assert_eq!(culture(&g), 4.0);
    g.players[0].techs.insert(crate::name!("castles"));
    let paid = |g: &Game| g.swan_king_tourism(0).iter().map(|it| it.2).sum::<f64>();
    let with_it = paid(&g);
    g.map.tiles.get_mut(&beside).unwrap().wonder_foundation = Some(crate::name!("canal"));
    assert_eq!((culture(&g), with_it - paid(&g)), (0.0, 4.0));
}

#[cfg(any())]
fn league_yongle_draws_once_per_city_and_threshold_even_after_a_reload() {
    use crate::setup::BaseRuleset;
    let counts = |g: &Game| {
        let p = &g.players[0];
        (p.boosted_techs.len(), p.boosted_civics.len())
    };
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut g, capital, second) = two_cities("China", 6);
        g.base_ruleset = base;
        g.rules =
            crate::rules::Rules::for_game(g.seed, None, base, crate::setup::FutureEra::Classic);
        let (t, c) = counts(&g);
        g.cities.get_mut(&capital).unwrap().pop = 12;
        g.increase_city_population(capital, 6);
        assert_eq!(counts(&g), (t, c), "Qin");
        led_by(&mut g, "LEADER_YONGLE");
        g.cities.get_mut(&capital).unwrap().pop = 12;
        let one = usize::from(base.uses_bbg());
        g.increase_city_population(capital, 1);
        assert_eq!(counts(&g), (t + one, c));
        g.increase_city_population(capital, 5);
        assert_eq!(counts(&g), (t + one, c + one));
        let state = serde_json::to_value(&g).unwrap();
        let mut saved: Game = serde_json::from_value(state).unwrap();
        assert_eq!(counts(&saved), counts(&g));
        saved.cities.get_mut(&capital).unwrap().pop = 12;
        saved.increase_city_population(capital, 6);
        assert_eq!(counts(&saved), counts(&g), "regrowth");
        saved.cities.get_mut(&second).unwrap().pop = 12;
        saved.increase_city_population(second, 6);
        assert_eq!(counts(&saved), (t + 2 * one, c + 2 * one));
    }
}

#[cfg(any())]
fn league_lijia_keeps_the_ten_citizen_gate_and_pays_fractional_income() {
    use crate::setup::BaseRuleset;
    for base in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, capital, _) = two_cities("China", 6);
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        led_by(&mut g, "LEADER_YONGLE");
        for pop in [9, 10, 13, 21] {
            g.cities.get_mut(&capital).unwrap().pop = pop;
            let paid = flat(&g, LeaderYields::Yongle, capital);
            let n = if pop >= 10 { f64::from(pop) } else { 0.0 };
            assert!((paid.science - n * 0.7).abs() < 1e-8);
            assert_eq!((paid.culture, paid.gold), (0.5 * n, 0.5 * n));
        }
        let yongle = g.city_yields(capital);
        led_by(&mut g, "LEADER_QIN");
        let qin = g.city_yields(capital);
        assert!(
            yongle.science > qin.science && yongle.gold > qin.gold && yongle.culture > qin.culture
        );
    }
}

#[cfg(any())]
fn yongle_pays_by_the_citizen_from_ten() {
    let (mut g, capital, _) = two_cities("China", 6);
    g.cities.get_mut(&capital).unwrap().pop = 9;
    assert_eq!(flat(&g, LeaderYields::Yongle, capital), all_six(0.0));
    g.cities.get_mut(&capital).unwrap().pop = 10;
    let paid = flat(&g, LeaderYields::Yongle, capital);
    assert_eq!((paid.science, paid.culture, paid.gold), (10.0, 10.0, 20.0));
    let row = LeaderYields::of_civ("China").unwrap();
    assert_eq!(g.leader_yields(0, row), None, "Qin is China's default");
    led_by(&mut g, "LEADER_YONGLE");
    assert_eq!(g.leader_yields(0, row), Some(LeaderYields::Yongle));
}

/// `VIETNAM_*_FOREST_CULTURE` and its siblings are all Amount 1; the host paid
/// one a building on turn 203 too.
#[cfg(any())]
fn a_vietnamese_building_in_the_woods_pays_one_culture_in_every_era() {
    let (mut g, capital, _) = two_cities("Vietnam", 6);
    let campus = build(&mut g, capital, "campus", 0);
    let bare = {
        let mut ys = Yields::default();
        g.add_building_yields(&g.cities[&capital], &mut ys);
        ys
    };
    g.cities
        .get_mut(&capital)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    let open = {
        let mut ys = Yields::default();
        g.add_building_yields(&g.cities[&capital], &mut ys);
        ys
    };
    assert!(open.science > bare.science);
    g.map.tiles.get_mut(&campus).unwrap().feature = Some(crate::name!("forest"));
    for era in [0, 2, 4, 7] {
        g.world_era = era;
        let mut ys = Yields::default();
        g.add_building_yields(&g.cities[&capital], &mut ys);
        assert_eq!(ys.culture, open.culture + 1.0, "world era {era}");
    }
}

#[cfg(any())]
fn league_steam_pays_for_factories_plants_and_working_lighthouses() {
    use crate::setup::BaseRuleset;
    for base in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, capital, _) = two_cities("England", 6);
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        led_by(&mut g, "LEADER_VICTORIA_ALT");
        let industrial = build(&mut g, capital, "industrial_zone", 0);
        let harbor = build(&mut g, capital, "royal_navy_dockyard", 1);
        let prod = |g: &Game| percent(g, LeaderYields::AgeOfSteam, capital).production;
        for (building, expected) in [
            ("workshop", 0.0),
            ("factory", 5.0),
            ("coal_power_plant", 10.0),
        ] {
            g.cities
                .get_mut(&capital)
                .unwrap()
                .buildings
                .push(Name::new(building));
            assert_eq!(prod(&g), expected);
        }
        g.map.tiles.get_mut(&industrial).unwrap().pillaged = true;
        assert_eq!(prod(&g), 10.0, "buildings have their own damage marks");
        for (building, expected) in [("factory", 5.0), ("coal_power_plant", 0.0)] {
            g.cities
                .get_mut(&capital)
                .unwrap()
                .pillaged_buildings
                .insert(Name::new(building));
            assert_eq!(prod(&g), expected);
        }
        let points = |g: &Game| {
            g.great_person_points_per_turn(0)
                .get("engineer")
                .copied()
                .unwrap_or(0.0)
        };
        let baseline = points(&g);
        g.cities
            .get_mut(&capital)
            .unwrap()
            .buildings
            .push(crate::name!("lighthouse"));
        assert_eq!(points(&g), baseline + 1.0);
        g.map.tiles.get_mut(&harbor).unwrap().pillaged = true;
        assert_eq!(points(&g), baseline + 1.0);
        g.cities
            .get_mut(&capital)
            .unwrap()
            .pillaged_buildings
            .insert(crate::name!("lighthouse"));
        assert_eq!(points(&g), baseline);
        g.cities
            .get_mut(&capital)
            .unwrap()
            .pillaged_buildings
            .remove(&crate::name!("lighthouse"));
        g.map.tiles.get_mut(&harbor).unwrap().pillaged = false;
        led_by(&mut g, "LEADER_VICTORIA");
        assert_eq!(points(&g), baseline);
    }
}

#[cfg(any())]
fn the_age_of_steam_pays_a_tenth_for_each_step_of_industry() {
    let (mut g, capital, _) = two_cities("England", 6);
    let row = LeaderYields::AgeOfSteam;
    assert!(
        g.leader_yields(0, row).is_none(),
        "a simulated England is led by the other Victoria"
    );
    led_by(&mut g, "LEADER_VICTORIA_ALT");
    assert!(g.leader_yields(0, row).is_some());
    build(&mut g, capital, "industrial_zone", 0);
    for (building, expected) in [
        ("workshop", 10.0),
        ("factory", 20.0),
        ("oil_power_plant", 30.0),
    ] {
        g.cities
            .get_mut(&capital)
            .unwrap()
            .buildings
            .push(Name::new(building));
        let paid = percent(&g, row, capital);
        assert_eq!((paid.production, paid.total()), (expected, expected));
    }
}

#[cfg(any())]
fn saladin_is_paid_a_tenth_more_in_a_city_with_his_worship_building() {
    let (mut g, capital, second) = two_cities("Arabia", 6);
    let row = LeaderYields::of_civ("Arabia").unwrap();
    assert_eq!(g.leader_yields(0, row), Some(LeaderYields::Saladin));
    g.players[0].religion = Some("Islam".to_string());
    g.players[0]
        .religion_beliefs
        .push(crate::name!("cathedral"));
    build(&mut g, capital, "holy_site", 0);
    assert_eq!(percent(&g, row, capital), all_six(0.0));
    let city = g.cities.get_mut(&capital).unwrap();
    city.buildings.push(crate::name!("cathedral"));
    let paid = percent(&g, row, capital);
    assert_eq!((paid.science, paid.culture, paid.faith), (10.0, 10.0, 10.0));
    assert_eq!((paid.food, paid.production, paid.gold), (0.0, 0.0, 0.0));
    assert_eq!(percent(&g, row, second), all_six(0.0));
    led_by(&mut g, "LEADER_SALADIN_ALT");
    assert_eq!(g.leader_yields(0, row), None);
}

#[cfg(any())]
fn arabia_gets_one_league_prophet_point_for_astrology_under_either_leader() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        for leader in ["LEADER_SALADIN", "LEADER_SALADIN_ALT"] {
            let (mut g, _, _) = two_cities("Arabia", 6);
            g.base_ruleset = base;
            g.rules = crate::rules::Rules::base(base);
            led_by(&mut g, leader);
            let points = |g: &Game| {
                g.great_person_points_per_turn(0)
                    .get("prophet")
                    .copied()
                    .unwrap_or(0.0)
            };
            assert_eq!(points(&g), 0.0);
            g.players[0].techs.insert(crate::name!("astrology"));
            assert_eq!(points(&g), if base.uses_bbg() { 1.0 } else { 0.0 });
            g.players[0].civ = "Egypt".into();
            assert_eq!(points(&g), 0.0);
        }
    }
}

#[cfg(any())]
fn the_viziers_worship_bonus_counts_reformed_church_and_complete_religion_independently() {
    use crate::setup::BaseRuleset;
    for base in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut g, capital, other) = two_cities("Arabia", 6);
        g.base_ruleset = base;
        g.rules = crate::rules::Rules::base(base);
        led_by(&mut g, "LEADER_SALADIN");
        let row = g.leader_yields(0, LeaderYields::Saladin).unwrap();
        build(&mut g, capital, "holy_site", 0);
        let house = crate::name!("pagoda");
        g.cities.get_mut(&capital).unwrap().buildings.push(house);
        g.players[0].religion = Some("Islam".into());
        g.players[0].religion_beliefs = vec![
            crate::name!("earth_goddess"),
            crate::name!("work_ethic"),
            crate::name!("just_war"),
            house,
        ];
        for (founder, reformed, expected) in [
            (false, false, 5.0),
            (false, true, 10.0),
            (true, false, 10.0),
            (true, true, 15.0),
        ] {
            let mut check = g.clone();
            if founder {
                check.players[0]
                    .religion_beliefs
                    .push(crate::name!("pilgrimage"));
            }
            if reformed {
                check.players[0]
                    .civics
                    .insert(crate::name!("reformed_church"));
            }
            assert_eq!(
                percent(&check, row, capital),
                Yields {
                    science: expected,
                    culture: expected,
                    faith: expected,
                    ..Yields::default()
                }
            );
            assert_eq!(percent(&check, row, other), Yields::default());
            check
                .cities
                .get_mut(&capital)
                .unwrap()
                .pillaged_buildings
                .insert(house);
            assert_eq!(percent(&check, row, capital), Yields::default());
        }
        led_by(&mut g, "LEADER_SALADIN_ALT");
        assert_eq!(g.leader_yields(0, row), None);
    }
}
