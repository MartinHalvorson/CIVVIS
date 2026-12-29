use super::*;

/// Player 0's capital on one continent, Rome's city on a second one, and a
/// third left empty, all of it grass. Nobody has a unit.
fn three_continents(civ: &str, leader: Option<&str>) -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 60, 24, 86_941, 200, 0, true);
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        tile.continent = Some((pos.0.clamp(0, 59) / 20) as usize);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let home = g.place_city(0, (8, 12), None);
    let abroad = g.place_city(1, (28, 12), None);
    g.players[0].civ = civ.to_string();
    g.players[1].civ = "Egypt".to_string();
    if let Some(leader) = leader {
        Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
            .insert(0, leader.to_string());
    }
    (g, home, abroad)
}

fn caesar() -> (Game, u32, u32) {
    three_continents("Rome", Some("LEADER_JULIUS_CAESAR"))
}

fn varangian() -> (Game, u32, u32) {
    three_continents("Norway", Some("LEADER_HARALD_ALT"))
}

fn kinds(g: &Game, pid: usize) -> Vec<String> {
    g.player_unit_ids(pid)
        .into_iter()
        .map(|uid| g.units[&uid].kind.to_string())
        .collect()
}

#[cfg(any())]
fn caesar_is_paid_more_as_metal_casting_and_steel_come_in() {
    let (mut g, ..) = caesar();
    assert_eq!(g.caesar_spoils(0), 300.0);
    g.players[0].techs.insert(crate::name!("metal_casting"));
    assert_eq!(g.caesar_spoils(0), 500.0);
    g.players[0].techs.insert(crate::name!("steel"));
    assert_eq!(g.caesar_spoils(0), 700.0);
    let (trajan, ..) = three_continents("Rome", None);
    assert_eq!(trajan.caesar_spoils(0), 0.0);
}

#[cfg(any())]
fn a_barbarian_camp_pays_caesar_seven_times_over() {
    let paid = |leader: Option<&str>| {
        let (mut g, ..) = three_continents("Rome", leader);
        let camp = (12, 12);
        g.barb_camps.insert(camp, 100);
        let uid = g.spawn_unit("warrior", 0, camp);
        let before = g.players[0].gold;
        assert!(g.clear_barbarian_camp(uid, camp, false));
        g.players[0].gold - before
    };
    let trajan = paid(None);
    assert!(trajan > 0.0);
    assert!((paid(Some("LEADER_JULIUS_CAESAR")) - 7.0 * trajan).abs() < 1e-9);
}

#[cfg(any())]
fn caesar_is_paid_once_for_each_city_he_conquers() {
    let (mut g, _, abroad) = caesar();
    let mut before = g.players[0].gold;
    g.pay_caesar_for_a_city(0, abroad);
    let once = g.players[0].gold - before;
    assert!((once - g.one_time_yield(300.0)).abs() < 1e-9);
    before = g.players[0].gold;
    g.pay_caesar_for_a_city(0, abroad);
    assert_eq!(g.players[0].gold, before);

    // By conquest, and not by any other change of hands.
    let taken = |conquest: bool| {
        let (mut g, _, abroad) = caesar();
        g.transfer_city(abroad, 0, conquest);
        g.players[0]
            .counters
            .contains_key(&format!("caesar_paid:{abroad}"))
    };
    assert!(taken(true));
    assert!(!taken(false));
}

#[cfg(any())]
fn caesar_fights_barbarians_better_and_keeps_learning_from_them() {
    let (g, ..) = caesar();
    let (trajan, ..) = three_continents("Rome", None);
    let barbarians = g.barb_pid.expect("the board seats Barbarians");
    let against = |g: &Game, foe: usize| {
        let mut g = g.clone();
        let uid = g.spawn_unit("warrior", 0, (10, 12));
        g.vs_bonus(&g.units[&uid], foe)
    };
    assert_eq!(against(&g, barbarians) - against(&trajan, barbarians), 5.0);
    assert_eq!(against(&g, 1), against(&trajan, 1));

    let learnt = |mut g: Game| {
        let barbarians = g.barb_pid.unwrap();
        let uid = g.spawn_unit("warrior", 0, (10, 12));
        g.units.get_mut(&uid).unwrap().level = 2;
        let foe = g.spawn_unit("spearman", barbarians, (11, 12));
        let foe = g.units[&foe].clone();
        let before = g.units[&uid].xp;
        g.award_unit_combat_xp(uid, &foe, false, true, true);
        g.units[&uid].xp - before
    };
    assert_eq!(learnt(trajan), 1);
    assert!(learnt(g) > 1);
}

#[cfg(any())]
fn the_varangian_pays_two_gold_less_a_unit_and_a_quarter_of_a_levy() {
    let bill = |leader: Option<&str>| {
        let (mut g, ..) = three_continents("Norway", leader);
        g.spawn_unit("archer", 0, (10, 12));
        g.spawn_unit("knight", 0, (11, 12));
        (
            g.modeled_unit_maintenance(0),
            g.unit_maintenance_discount(0),
        )
    };
    // An Archer costs 1 and a Knight 4.
    assert_eq!(bill(None), (5.0, 0.0));
    assert_eq!(bill(Some("LEADER_HARALD_ALT")), (2.0, 2.0));
    let (g, ..) = varangian();
    assert_eq!(g.leader_levy_discount_pct(0), 75.0);
    let (konge, ..) = three_continents("Norway", None);
    assert_eq!(konge.leader_levy_discount_pct(0), 0.0);
}

#[cfg(any())]
fn a_hired_unit_pays_the_varangian_for_a_kill() {
    let (mut g, ..) = varangian();
    let uid = g.spawn_unit("swordsman", 0, (10, 12));
    let mut hired = g.units[&uid].clone();
    let before = g.players[0].faith;
    g.pay_varangian_kill(&hired, 40.0);
    assert_eq!(g.players[0].faith, before);
    hired.levied_from = Some(1);
    let science = g.players[0].research_overflow;
    let culture = g.players[0].civic_overflow;
    g.pay_varangian_kill(&hired, 40.0);
    let paid = g.one_time_yield(20.0);
    assert!((g.players[0].faith - before - paid).abs() < 1e-9);
    assert!((g.players[0].research_overflow - science - paid).abs() < 1e-9);
    assert!((g.players[0].civic_overflow - culture - paid).abs() < 1e-9);
}

#[cfg(any())]
fn only_the_other_harald_raids_the_coast_with_longships() {
    let raids = |leader: Option<&str>| {
        let (mut g, ..) = three_continents("Norway", leader);
        let uid = g.spawn_unit("galley", 0, (10, 12));
        let galley = g.units[&uid].clone();
        g.can_coastal_raid(0, &galley)
    };
    assert!(raids(None));
    assert!(raids(Some("LEADER_HARDRADA")));
    assert!(!raids(Some("LEADER_HARALD_ALT")));
}

#[cfg(any())]
fn victoria_is_paid_for_the_first_city_on_each_continent() {
    let (mut g, ..) = three_continents("England", None);
    g.players[0].techs.insert(crate::name!("bronze_working"));
    g.players[0].techs.insert(crate::name!("iron_working"));
    let before = g.trade_capacity(0);
    g.found_city_for(0, (12, 6), None);
    assert!(kinds(&g, 0).is_empty(), "a city at home brings nothing");
    g.found_city_for(0, (48, 12), None);
    assert_eq!(kinds(&g, 0), ["swordsman"]);
    assert_eq!(g.trade_capacity(0), before + 1);
    g.found_city_for(0, (50, 14), None);
    assert_eq!(kinds(&g, 0).len(), 1, "the second there brings nothing");
    g.found_city_for(0, (24, 4), None);
    assert_eq!(kinds(&g, 0).len(), 2);
    assert_eq!(g.trade_capacity(0), before + 2);

    for leader in ["LEADER_ELIZABETH", "LEADER_VICTORIA_ALT"] {
        let (mut g, ..) = three_continents("England", Some(leader));
        g.found_city_for(0, (48, 12), None);
        assert!(kinds(&g, 0).is_empty(), "{leader}");
        assert_eq!(g.pax_britannica_trade_routes(0), 0);
    }
}

#[cfg(any())]
fn a_rebuilt_board_does_not_pay_victoria_twice() {
    let (mut g, ..) = three_continents("England", None);
    g.found_city_for(0, (48, 12), None);
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    g.players[0].counters.remove(&format!("{PAX_BRITANNICA}2"));
    g.found_city_for(0, (50, 14), None);
    assert!(kinds(&g, 0).is_empty());

    // Nor for the first there, which stands already: its route alone counts.
    let (mut g, ..) = three_continents("England", None);
    let before = g.trade_capacity(0);
    g.place_city(0, (48, 12), None);
    assert!(kinds(&g, 0).is_empty());
    assert_eq!(g.trade_capacity(0), before + 1);
}

#[cfg(any())]
fn a_royal_navy_dockyard_launches_the_strongest_ship() {
    let ships = |leader: Option<&str>, district: &str| {
        let (mut g, ..) = three_continents("England", leader);
        let berth = (10, 12);
        g.map.tiles.get_mut(&berth).unwrap().terrain = crate::name!("coast");
        g.players[0].techs.insert(crate::name!("sailing"));
        g.players[0].techs.insert(crate::name!("shipbuilding"));
        g.launch_from_dockyard(0, district, berth);
        kinds(&g, 0)
    };
    let strongest = ships(None, "royal_navy_dockyard");
    assert_eq!(strongest.len(), 1);
    assert_eq!(strongest, ["galley"]);
    assert!(ships(None, "harbor").is_empty());
    assert!(ships(Some("LEADER_ELIZABETH"), "royal_navy_dockyard").is_empty());
}

/// Two Envoys came every 7 or 8 turns to him under Theocracy with five Stave
/// Churches, which 5 Influence a turn toward 75 would have brought in 15.
#[cfg(any())]
fn a_stave_church_pays_the_varangian_influence() {
    let paid = |leader: Option<&str>, pillaged: bool| {
        let (mut g, home, _) = three_continents("Norway", leader);
        g.players[0].government = Some("theocracy".to_string());
        let stave = crate::name!("stave_church");
        crate::game::install_test_district(&mut g, home, "holy_site");
        let city = g.cities.get_mut(&home).unwrap();
        city.buildings.push(stave);
        if pillaged {
            city.pillaged_buildings.insert(stave);
        }
        g.board_written();
        let before = g.players[0].influence;
        g.process_influence(0);
        g.players[0].influence - before
    };
    let varangian = Some("LEADER_HARALD_ALT");
    assert_eq!(paid(None, false), 5.0);
    assert_eq!(paid(varangian, false), 6.0);
    assert_eq!(paid(varangian, true), 5.0);
}

#[cfg(any())]
fn a_league_stave_church_pays_for_visible_resources_in_place_of_woods_adjacency() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let (mut game, home, _) = three_continents("Norway", None);
        game.rules = crate::rules::Rules::base(base);
        game.base_ruleset = base;
        let site = crate::game::install_test_district(&mut game, home, "holy_site");
        let plot = game
            .nbrs(site)
            .into_iter()
            .find(|pos| {
                game.map.tiles[pos].owner_city == Some(home) && *pos != game.cities[&home].pos
            })
            .unwrap();
        let stave = crate::name!("stave_church");
        game.cities.get_mut(&home).unwrap().buildings.push(stave);
        for (terrain, resource, revealed, faith) in [
            ("grassland", None, false, 0.0),
            ("grassland", Some("deer"), false, 1.0),
            ("coast", Some("fish"), false, 1.0),
            ("grassland", Some("iron"), false, 0.0),
            ("grassland", Some("iron"), true, 1.0),
        ] {
            let mut with = game.clone();
            if revealed {
                with.players[0].techs.insert(crate::name!("bronze_working"));
            }
            let woods = terrain == "grassland" && resource != Some("iron");
            let tile = with.map.tiles.get_mut(&plot).unwrap();
            tile.terrain = Name::new(terrain);
            tile.resource = resource.map(Name::new);
            tile.feature = woods.then_some(crate::name!("forest"));
            with.board_written();
            let mut pillaged = with.clone();
            pillaged
                .cities
                .get_mut(&home)
                .unwrap()
                .pillaged_buildings
                .insert(stave);
            let worked = with.workable_tile_yields(plot);
            let before = pillaged.workable_tile_yields(plot);
            assert_eq!(
                worked.faith - before.faith,
                if base.uses_bbg() { faith } else { 0.0 },
                "{base:?}/{resource:?}"
            );
            assert_eq!(
                worked.production - before.production,
                if terrain == "coast" { 1.0 } else { 0.0 }
            );
            let adjacency = |g: &Game| g.district_yields(crate::name!("holy_site"), site).faith;
            assert_eq!(
                adjacency(&with) - adjacency(&pillaged),
                if woods && !base.uses_bbg() { 1.0 } else { 0.0 }
            );
        }
    }
}
