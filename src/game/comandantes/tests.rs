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

/// `deed` joins and stands at `at`.
fn stands(g: &mut Game, deed: Deed, at: Pos) -> u32 {
    let him = g.a_comandante_for_a_test(deed.id(), at);
    g.relocate(him, at);
    him
}

/// `deed` joins, stands at `at` and is told to retire.
fn retires(g: &mut Game, deed: Deed, at: Pos) -> bool {
    let him = stands(g, deed, at);
    assert_eq!(
        g.can_retire_commander(0, him),
        g.legal_actions(0)
            .contains(&Action::RetireGreatPerson { unit: him })
    );
    let done = g.apply(0, &Action::RetireGreatPerson { unit: him }).is_ok();
    assert_eq!(g.units.contains_key(&him), !done);
    if !done {
        g.remove_unit(him);
    }
    done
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
    let people: BTreeSet<Name> = g
        .great_commanders
        .iter()
        .map(|commander| commander.person.unwrap())
        .collect();
    assert_eq!(people.len(), DEEDS.len());
    assert!(people.iter().all(|person| Deed::of(*person).is_some()));
}

#[cfg(any())]
fn he_stands_in_the_capital_or_where_the_encampment_is() {
    let mut g = board("Gran Colombia");
    let soldier = g.spawn_unit("warrior", 0, (11, 12));
    assert_eq!(g.commander_strength(&g.units[&soldier]), 0.0);
    g.a_comandante_joins(0);
    assert_eq!(g.great_commanders[0].pos, HOME);
    assert_eq!(g.commander_strength(&g.units[&soldier]), 5.0);
    assert_eq!(g.commander_movement(&g.units[&soldier]), 0.0);

    let other = g.place_city(0, (20, 12), None);
    crate::game::install_test_district(&mut g, other, "encampment");
    g.a_comandante_joins(0);
    assert_eq!(g.great_commanders[1].pos, (20, 12));
}

#[cfg(any())]
fn a_dead_seat_is_given_none() {
    let mut g = board("Gran Colombia");
    g.players[0].alive = false;
    g.a_comandante_joins(0);
    assert_eq!(known(&g), 0);
}

#[cfg(any())]
fn each_retires_only_where_there_is_somebody_he_is_for() {
    let mut g = board("Gran Colombia");
    let here = (14, 12);
    let somebody = [
        Deed::Piar,
        Deed::Paez,
        Deed::Marino,
        Deed::Montilla,
        Deed::Macgregor,
        Deed::Ribas,
        Deed::Urdaneta,
    ];
    for deed in somebody {
        assert!(!retires(&mut g, deed, here), "{deed:?}");
    }
    // Two tiles away: near enough for those who teach everybody about them.
    let horseman = g.spawn_unit("horseman", 0, (16, 12));
    for deed in [Deed::Piar, Deed::Marino, Deed::Macgregor, Deed::Ribas] {
        assert!(!retires(&mut g, deed, here), "{deed:?}");
    }
    for deed in [Deed::Paez, Deed::Montilla, Deed::Urdaneta] {
        assert!(retires(&mut g, deed, here), "{deed:?}");
    }
    assert!(!retires(&mut g, Deed::Sucre, (16, 12)));
    for deed in [Deed::Piar, Deed::Macgregor] {
        assert!(retires(&mut g, deed, (16, 12)), "{deed:?}");
    }
    assert_eq!(Game::comandante_strength(&g.units[&horseman]), 11.0);
}

#[cfg(any())]
fn what_he_teaches_stays_with_those_within_two_tiles() {
    let mut g = board("Gran Colombia");
    let near: Vec<u32> = [(12, 12), (14, 12)]
        .map(|pos| g.spawn_unit("warrior", 0, pos))
        .to_vec();
    let far = g.spawn_unit("warrior", 0, (15, 12));
    let archer = g.spawn_unit("archer", 0, (13, 12));
    let theirs = g.spawn_unit("warrior", 1, (11, 12));
    let taught = |g: &Game, unit: u32| {
        let unit = &g.units[&unit];
        (g.wonder_strength(unit), g.ability_against_district(unit))
    };
    assert_eq!(taught(&g, near[0]), (0.0, 0.0));
    assert!(retires(&mut g, Deed::Marino, (12, 12)));
    for unit in &near {
        assert_eq!(taught(&g, *unit), (4.0, 0.0));
    }
    for unit in [far, archer, theirs] {
        assert_eq!(taught(&g, unit), (0.0, 0.0));
    }
    assert!(retires(&mut g, Deed::Montilla, (12, 12)));
    assert_eq!(taught(&g, near[1]), (4.0, 4.0));
    assert_eq!(taught(&g, archer), (0.0, 4.0));
    assert_eq!(taught(&g, far), (0.0, 0.0));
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
        assert!(retires(&mut g, Deed::Macgregor, (12, 12)));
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
    assert!(retires(&mut g, Deed::Sucre, (14, 12)));
    let raised = g.player_unit_ids(0);
    assert_eq!(raised.len(), 1);
    let unit = &g.units[&raised[0]];
    assert_eq!((unit.kind, unit.pos), (crate::name!("swordsman"), (14, 12)));
    assert!(unit.free_upkeep);
    assert_eq!(unit.xp, Game::promotion_threshold(1));

    g.players[0].civics.insert(crate::name!("foreign_trade"));
    let routes = g.trade_capacity(0);
    assert!(retires(&mut g, Deed::Narino, (14, 12)));
    assert_eq!(g.trade_capacity(0), routes + 1);
    let trader = |unit: &u32| g.units[unit].kind == "trader" && g.units[unit].pos == HOME;
    assert!(g.player_unit_ids(0).iter().any(trader));
}

#[cfg(any())]
fn santander_brings_a_governor_title() {
    let mut g = board("Gran Colombia");
    let titles = g.governor_titles_available(0);
    assert!(retires(&mut g, Deed::Santander, (14, 12)));
    assert_eq!(g.governor_titles_available(0), titles + 1);
}

#[cfg(any())]
fn ribas_strikes_every_enemy_within_two_tiles() {
    let mut g = board("Gran Colombia");
    let mine = g.spawn_unit("warrior", 0, (12, 12));
    let hurt = g.spawn_unit("warrior", 1, (14, 12));
    let weak = g.spawn_unit("archer", 1, (11, 12));
    let far = g.spawn_unit("warrior", 1, (15, 12));
    g.units.get_mut(&weak).unwrap().hp = 20;
    // At peace there is nobody to strike.
    assert!(!retires(&mut g, Deed::Ribas, (12, 12)));
    g.start_war(0, 1, casus_belli_profile("surprise_war").unwrap(), None)
        .unwrap();
    assert!(retires(&mut g, Deed::Ribas, (12, 12)));
    assert_eq!(g.units[&hurt].hp, 70);
    assert!(!g.units.contains_key(&weak));
    assert_eq!((g.units[&far].hp, g.units[&mine].hp), (100, 100));
}

#[cfg(any())]
fn urdaneta_has_everybody_on_land_move_and_attack_again() {
    let mut g = board("Gran Colombia");
    let near = [("warrior", (12, 12)), ("builder", (14, 12))].map(|(k, at)| g.spawn_unit(k, 0, at));
    let far = g.spawn_unit("warrior", 0, (15, 12));
    for unit in [near[0], near[1], far] {
        let unit = g.units.get_mut(&unit).unwrap();
        (unit.moves_left, unit.attacks_left) = (0.0, 0);
    }
    assert!(retires(&mut g, Deed::Urdaneta, (12, 12)));
    for unit in near {
        // 2 and Gran Colombia's own 1.
        assert_eq!(g.units[&unit].moves_left, 3.0);
    }
    assert_eq!(g.units[&near[0]].attacks_left, 1);
    assert_eq!(
        (g.units[&far].moves_left, g.units[&far].attacks_left),
        (0.0, 0)
    );
}

#[cfg(any())]
fn whoever_retires_heals_the_llaneros_within_two_tiles() {
    let mut g = board("Gran Colombia");
    let near = g.spawn_unit("llanero", 0, (12, 12));
    let far = g.spawn_unit("llanero", 0, (13, 12));
    for unit in [near, far] {
        g.units.get_mut(&unit).unwrap().hp = 40;
    }
    assert!(retires(&mut g, Deed::Santander, HOME));
    assert_eq!((g.units[&near].hp, g.units[&far].hp), (100, 40));
}
