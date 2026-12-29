use super::*;

/// Seat 0's city at (10, 12) and seat 1's at (15, 12), on flat grass.
fn neighbours(civ: &str) -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 60, 24, 77_311, 200, 0, false);
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
        g.players[pid].religion = None;
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = civ.to_string();
    g.players[1].civ = "Egypt".to_string();
    let ours = g.place_city(0, (10, 12), None);
    let theirs = g.place_city(1, (15, 12), None);
    (g, ours, theirs)
}

fn follow(g: &mut Game, cid: u32, pop: i32, nobody: f64, faiths: &[(&str, f64)]) {
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = pop;
    city.atheist_pressure = nobody;
    city.pressure.clear();
    for (faith, pressure) in faiths {
        city.pressure.insert(faith.to_string(), *pressure);
    }
}

/// Logged cities on the turn they changed faith: their Citizens, the Pressure of
/// nobody's faith, that of the others, what the new faith had, and what it gained.
/// The last three were Poland's doing.
#[cfg(any())]
fn a_conversion_adds_what_the_logged_ones_did() {
    for (pop, others, had, times, gained) in [
        (16, 3469.64, 0.0, 1, 3470.64),
        (4, 2858.0, 0.0, 1, 2859.0),
        (17, 8070.0, 0.0, 1, 8545.7),
        (21, 1974.66, 0.0, 1, 2069.69),
        (15, 1912.83, 1133.0, 1, 2116.88),
        (9, 11_471.1, 3877.5, 1, 13_177.5),
        (19, 1784.59, 1704.66, 1, 1969.24),
        (10, 1754.0, 286.0, 2, 3510.0),
        (2, 1519.0, 0.0, 2, 3040.0),
        (11, 3235.5, 257.0, 2, 7108.0),
    ] {
        let (mut g, _, theirs) = neighbours("Rome");
        follow(
            &mut g,
            theirs,
            pop,
            50.0,
            &[("old", others - 60.0), ("older", 10.0), ("new", had)],
        );
        g.convert_city_outright(theirs, "new", times);
        let city = &g.cities[&theirs];
        assert_eq!(g.city_religion(city), Some("new"), "of {pop}");
        let added = city.pressure["new"] - had;
        assert!((added - gained).abs() < 0.02, "{added} in a city of {pop}");
        assert_eq!(city.pressure["old"], others - 60.0, "the others stay");
    }
}

#[cfg(any())]
fn a_city_that_follows_the_faith_is_left_alone() {
    let (mut g, _, theirs) = neighbours("Rome");
    follow(&mut g, theirs, 9, 350.0, &[("new", 1106.5)]);
    g.convert_city_outright(theirs, "new", 2);
    assert_eq!(g.cities[&theirs].pressure["new"], 1106.5);
}

/// `civvis-t12-20261212T153604Z`, turn 209: our city of ten lost a Plantation to
/// a Polish Fort and went from 286 Pressure of Poland's faith to 3,800, four of
/// them the turn's own.
#[cfg(any())]
fn a_polish_culture_bomb_converts_the_city_that_loses_land() {
    let bomb = |civ: &str, takes_owned: bool, faith_at_home: bool, founded: Option<&str>| {
        let (mut g, ours, theirs) = neighbours(civ);
        g.players[0].religion = founded.map(str::to_string);
        if faith_at_home {
            follow(&mut g, ours, 5, 0.0, &[("catholicism", 900.0)]);
        }
        follow(
            &mut g,
            theirs,
            10,
            50.0,
            &[("buddhism", 1704.0), ("catholicism", 286.0)],
        );
        let center = (12, 12);
        for pos in [center, (13, 12)] {
            if let Some(cid) = g.map.tiles[&pos].owner_city {
                let city = g.cities.get_mut(&cid).unwrap();
                city.owned_tiles.retain(|tile| *tile != pos);
            }
        }
        for (cid, pos) in [(ours, center), (theirs, (13, 12))] {
            g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(cid);
            g.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        }
        g.culture_bomb(ours, center, takes_owned);
        g.cities[&theirs].pressure["catholicism"]
    };
    let bombed = |civ: &str, takes_owned: bool, faith_at_home: bool| {
        bomb(civ, takes_owned, faith_at_home, Some("catholicism"))
    };
    assert_eq!(bombed("Poland", true, true), 3796.0);
    assert_eq!(bombed("Poland", false, true), 286.0, "no land lost");
    assert_eq!(bombed("Poland", true, false), 286.0, "no faith to give");
    assert_eq!(bombed("Rome", true, true), 286.0);
    // The faith is the one most of its cities follow, once she has founded any.
    let founded = |faith| bomb("Poland", true, true, faith);
    assert_eq!(founded(Some("islam")), 3796.0);
    assert_eq!(founded(None), 286.0, "no religion of her own");
}
