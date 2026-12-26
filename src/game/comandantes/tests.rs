use super::*;

const HOME: Pos = (10, 12);

/// Seat 0 as `civ` and Egypt on flat grass, a city each and no units.
fn board(civ: &str) -> Game {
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
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = civ.to_string();
    g.players[1].civ = "Egypt".to_string();
    g.place_city(0, HOME, None);
    g.place_city(1, (30, 12), None);
    g
}

/// `deed` joins and the turn's Great People are settled.
fn joins(g: &mut Game, deed: Deed) -> bool {
    g.players[0].counters.insert(deed.counter(), WAITS);
    g.comandantes_retire(0);
    g.players[0].counters[&deed.counter()] == RETIRED
}

fn enters_an_era(g: &mut Game) {
    let end = g.turn;
    g.world_era_countdown_end = Some(end);
    g.process_eras();
}

fn known(g: &Game) -> usize {
    let counters = &g.players[0].counters;
    counters
        .keys()
        .filter(|name| name.starts_with(COUNTER))
        .count()
}

#[cfg(any())]
fn one_joins_with_every_world_era_and_none_comes_twice() {
    let mut g = board("Gran Colombia");
    let mut rome = board("Rome");
    assert_eq!(known(&g), 0);
    for eras in 1..=4 {
        enters_an_era(&mut g);
        enters_an_era(&mut rome);
        assert_eq!((known(&g), known(&rome)), (eras, 0));
    }
    for _ in 0..12 {
        g.a_comandante_joins(0);
    }
    assert_eq!(known(&g), DEEDS.len());
}

#[cfg(any())]
fn a_live_board_and_a_dead_seat_are_given_none() {
    let mut g = board("Gran Colombia");
    g.players[0].alive = false;
    g.a_comandante_joins(0);
    assert_eq!(known(&g), 0);
}

#[cfg(any())]
fn he_waits_for_somebody_his_deed_is_for() {
    let mut g = board("Gran Colombia");
    for deed in [
        Deed::Piar,
        Deed::Paez,
        Deed::Marino,
        Deed::Montilla,
        Deed::Macgregor,
        Deed::Ribas,
    ] {
        assert!(!joins(&mut g, deed), "{deed:?}");
    }
    let horseman = g.spawn_unit("horseman", 0, (12, 12));
    g.comandantes_retire(0);
    let state = |deed: Deed| g.players[0].counters[&deed.counter()];
    // Nobody to strike, and nobody on foot.
    assert_eq!((state(Deed::Ribas), state(Deed::Marino)), (WAITS, WAITS));
    for deed in [Deed::Piar, Deed::Paez, Deed::Montilla, Deed::Macgregor] {
        assert_eq!(state(deed), RETIRED, "{deed:?}");
    }
    assert_eq!(Game::comandante_strength(&g.units[&horseman]), 11.0);
}

#[cfg(any())]
fn what_he_teaches_stays_with_those_beside_him() {
    let mut g = board("Gran Colombia");
    let near: Vec<u32> = [(12, 12), (13, 12)]
        .map(|pos| g.spawn_unit("warrior", 0, pos))
        .to_vec();
    let far = g.spawn_unit("warrior", 0, (20, 12));
    let archer = g.spawn_unit("archer", 0, (12, 12));
    let before = |g: &Game, unit: u32| {
        let unit = &g.units[&unit];
        (g.wonder_strength(unit), g.ability_against_district(unit))
    };
    assert_eq!(before(&g, near[0]), (0.0, 0.0));
    assert!(joins(&mut g, Deed::Marino));
    for unit in &near {
        assert_eq!(before(&g, *unit), (4.0, 0.0));
    }
    assert_eq!(before(&g, far), (0.0, 0.0));
    assert_eq!(before(&g, archer), (0.0, 0.0));
    assert!(joins(&mut g, Deed::Montilla));
    assert_eq!(before(&g, near[1]), (4.0, 4.0));
    assert_eq!(before(&g, archer), (0.0, 4.0));
    assert_eq!(before(&g, far), (0.0, 0.0));
}

#[cfg(any())]
fn macgregor_pays_half_the_units_price_in_gold() {
    for (kind, gold) in [
        ("warrior", 40.0),
        ("horseman", 80.0),
        ("crossbowman", 180.0),
    ] {
        let mut g = board("Gran Colombia");
        g.game_speed = GameSpeed::Online;
        let unit = g.spawn_unit(kind, 0, (12, 12));
        let had = g.players[0].gold;
        assert!(joins(&mut g, Deed::Macgregor));
        assert_eq!(g.players[0].gold - had, gold, "{kind}");
        assert_eq!(g.units[&unit].xp, Game::promotion_threshold(1));
    }
}

#[cfg(any())]
fn sucre_raises_the_strongest_land_unit_and_narino_a_trader() {
    let mut g = board("Gran Colombia");
    for tech in ["bronze_working", "iron_working"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    assert!(joins(&mut g, Deed::Sucre));
    let raised = g.player_unit_ids(0);
    assert_eq!(raised.len(), 1);
    let unit = &g.units[&raised[0]];
    assert_eq!(unit.kind, crate::name!("swordsman"));
    assert!(unit.free_upkeep);
    assert_eq!(unit.xp, Game::promotion_threshold(1));

    g.players[0].civics.insert(crate::name!("foreign_trade"));
    let routes = g.trade_capacity(0);
    assert!(joins(&mut g, Deed::Narino));
    assert_eq!(g.trade_capacity(0), routes + 1);
    assert!(g
        .player_unit_ids(0)
        .iter()
        .any(|unit| g.units[unit].kind == crate::name!("trader")));
}

#[cfg(any())]
fn santander_brings_a_governor_title() {
    let mut g = board("Gran Colombia");
    let titles = g.governor_titles_available(0);
    assert!(joins(&mut g, Deed::Santander));
    assert_eq!(g.governor_titles_available(0), titles + 1);
}

#[cfg(any())]
fn ribas_strikes_the_enemies_beside_a_soldier() {
    let mut g = board("Gran Colombia");
    let mine = g.spawn_unit("warrior", 0, (12, 12));
    let hurt = g.spawn_unit("warrior", 1, (13, 12));
    let weak = g.spawn_unit("archer", 1, (11, 12));
    let far = g.spawn_unit("warrior", 1, (16, 12));
    g.units.get_mut(&weak).unwrap().hp = 20;
    // At peace there is nobody to strike.
    assert!(!joins(&mut g, Deed::Ribas));
    g.start_war(0, 1, casus_belli_profile("surprise_war").unwrap(), None)
        .unwrap();
    g.comandantes_retire(0);
    assert_eq!(g.units[&hurt].hp, 70);
    assert!(!g.units.contains_key(&weak));
    assert_eq!((g.units[&far].hp, g.units[&mine].hp), (100, 100));
}

#[cfg(any())]
fn whoever_retires_heals_the_llaneros_beside_him() {
    let mut g = board("Gran Colombia");
    let near = g.spawn_unit("llanero", 0, (11, 12));
    let far = g.spawn_unit("llanero", 0, (16, 12));
    for unit in [near, far] {
        g.units.get_mut(&unit).unwrap().hp = 40;
    }
    // He joins in the capital, one tile from the first of them.
    assert!(joins(&mut g, Deed::Santander));
    assert_eq!((g.units[&near].hp, g.units[&far].hp), (100, 40));
}
