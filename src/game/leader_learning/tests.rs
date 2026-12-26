use super::*;

/// Seats on flat grass, a city each: 0 at (10, 12), 1 at (16, 12), and 2 at
/// (40, 12). Nobody has a unit.
fn board(civ: &str, leader: Option<&str>) -> (Game, [u32; 3]) {
    let mut g = Game::new_full(3, 60, 24, 41_207, 200, 0, false);
    for pid in 0..3 {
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
    let mut ids = [0; 3];
    for (pid, pos) in [(10, 12), (16, 12), (40, 12)].into_iter().enumerate() {
        ids[pid] = g.place_city(pid, pos, None);
    }
    for (pid, name) in [civ, "Egypt", "Sumeria"].into_iter().enumerate() {
        g.players[pid].civ = name.to_string();
    }
    if let Some(leader) = leader {
        Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
            .insert(0, leader.to_string());
    }
    (g, ids)
}

fn boosts(g: &Game) -> (usize, usize) {
    let player = &g.players[0];
    (player.boosted_techs.len(), player.boosted_civics.len())
}

fn give_districts(g: &mut Game, cid: u32, districts: &[&str]) {
    for (step, district) in districts.iter().enumerate() {
        let pos = (17 + step as i32, 13);
        g.map.tiles.get_mut(&pos).unwrap().district = Some(Name::new(district));
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(Name::new(district), pos);
    }
}

/// `religion` in every city of `cities`, founded by seat 0.
fn preach(g: &mut Game, cities: &[u32]) {
    g.players[0].religion = Some("Islam".to_string());
    for cid in cities {
        let city = g.cities.get_mut(cid).unwrap();
        city.pressure.clear();
        city.pressure.insert("Islam".to_string(), 5000.0);
    }
}

#[cfg(any())]
fn a_conquered_city_teaches_macedon_by_its_districts() {
    let taught_with =
        |civ: &str, districts: &[&str], conquest: bool, free: bool, unlocked: bool| {
            let (mut g, [_, egypt, _]) = board(civ, None);
            give_districts(&mut g, egypt, districts);
            // It learns from a district it could not build itself, too.
            for district in districts.iter().filter(|_| unlocked) {
                let spec = g.rules.districts[*district].clone();
                g.players[0].techs.extend(spec.tech);
                g.players[0].civics.extend(spec.civic);
            }
            g.players[1].is_free_city = free;
            g.transfer_city(egypt, 0, conquest);
            // As a village's: the earliest era with a boost left.
            let taught = &g.players[0];
            let techs = taught
                .boosted_techs
                .iter()
                .map(|tech| g.rules.techs[*tech].era);
            let civics = taught.boosted_civics.iter();
            let civics = civics.map(|civic| g.rules.civics[*civic].era);
            assert!(techs.chain(civics).all(|era| era == 0));
            boosts(&g)
        };
    let taught = |civ: &str, districts: &[&str], conquest: bool, free: bool| {
        taught_with(civ, districts, conquest, free, true)
    };
    let all = ["encampment", "campus", "holy_site", "theater_square"];
    assert_eq!(taught("Macedon", &all, true, false), (2, 2));
    assert_eq!(taught("Macedon", &["campus"], true, false), (1, 0));
    assert_eq!(taught("Macedon", &["holy_site"], true, false), (0, 1));
    assert_eq!(taught("Macedon", &["harbor"], true, false), (0, 0));
    assert_eq!(taught("Macedon", &all, false, false), (0, 0));
    assert_eq!(taught("Macedon", &all, true, true), (0, 0));
    assert_eq!(taught("Rome", &all, true, false), (0, 0));
    assert_eq!(taught_with("Macedon", &all, true, false, false), (2, 2));
}

#[cfg(any())]
fn alexanders_army_heals_in_a_wonder_city_and_never_tires() {
    let hp = |civ: &str, wonder: bool| {
        let (mut g, [_, egypt, _]) = board(civ, None);
        if wonder {
            g.cities
                .get_mut(&egypt)
                .unwrap()
                .wonders
                .insert(crate::name!("pyramids"), (17, 12));
        }
        let uid = g.spawn_unit("warrior", 0, (12, 12));
        g.units.get_mut(&uid).unwrap().hp = 30;
        g.transfer_city(egypt, 0, true);
        g.units[&uid].hp
    };
    assert_eq!(hp("Macedon", true), 100);
    assert_eq!(hp("Macedon", false), 30);
    assert_eq!(hp("Rome", true), 30);

    let tired = |civ: &str| {
        let (mut g, _) = board(civ, None);
        g.add_war_weariness(0, 1, 900.0);
        g.war_weariness_amenity_loss(0)
    };
    assert_eq!(tired("Macedon"), 0);
    assert!(tired("Rome") > 0);
}

#[cfg(any())]
fn the_last_prophet_goes_to_arabia_if_it_has_none() {
    let holders = |civ: &str, claimants: &[usize]| {
        let (mut g, _) = board(civ, None);
        assert_eq!(g.max_religions(), 3);
        for &pid in claimants {
            g.receive_great_prophet(pid);
        }
        g.players
            .iter()
            .filter(|player| player.prophet_pending)
            .map(|player| player.id)
            .collect::<Vec<_>>()
    };
    // Two places are still open after the first Prophet.
    assert_eq!(holders("Arabia", &[1]), [1]);
    assert_eq!(holders("Arabia", &[1, 2]), [0, 1, 2]);
    assert_eq!(holders("Rome", &[1, 2]), [1, 2]);
    // It has one already: the last place is nobody's by right.
    assert_eq!(holders("Arabia", &[0, 1]), [0, 1]);
}

#[cfg(any())]
fn arabia_is_paid_a_science_for_each_foreign_city_of_its_faith() {
    let science = |civ: &str| {
        let (mut g, cities) = board(civ, None);
        let before = g.founder_belief_yields(0).science;
        preach(&mut g, &cities);
        assert_eq!(
            g.founder_belief_has_science_or_culture(0),
            civ == "Arabia",
            "{civ}"
        );
        g.founder_belief_yields(0).science - before
    };
    assert_eq!(science("Arabia"), 2.0);
    assert_eq!(science("Rome"), 0.0);
}

#[cfg(any())]
fn saladins_worship_building_costs_a_tenth_and_counts_once_built() {
    let run = |civ: &str, leader: Option<&str>| {
        let (mut g, cities) = board(civ, leader);
        preach(&mut g, &cities);
        g.players[0]
            .religion_beliefs
            .push(crate::name!("cathedral"));
        assert!(!g.has_own_worship_building(&g.cities[&cities[0]]));
        give_districts(&mut g, cities[0], &["holy_site"]);
        let city = g.cities.get_mut(&cities[0]).unwrap();
        city.buildings.push(crate::name!("cathedral"));
        assert!(g.has_own_worship_building(&g.cities[&cities[0]]));
        g.worship_price_left(Some("Islam"))
    };
    assert_eq!(run("Arabia", None), 0.1);
    assert_eq!(run("Arabia", Some("LEADER_SALADIN")), 0.1);
    assert_eq!(run("Arabia", Some("LEADER_SALADIN_ALT")), 1.0);
    assert_eq!(run("Rome", None), 1.0);
}
