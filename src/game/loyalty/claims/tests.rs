use super::*;

/// Seat 1's city at (20, 12), and cities of seats 0 and 2 `apart` tiles to
/// either side of it, on open grass, everyone met.
fn between(apart: i32) -> (Game, u32, [u32; 2]) {
    let mut g = Game::new_full(3, 60, 24, 77_410, 200, 0, false);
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
    // Long enough for a Governor to be established.
    g.turn = 30;
    let west = g.place_city(0, (20 - apart, 12), None);
    let city = g.place_city(1, (20, 12), None);
    let east = g.place_city(2, (20 + apart, 12), None);
    for one in 0..3 {
        for other in 0..3 {
            if one != other {
                g.players[one].met.insert(other);
            }
        }
    }
    (g, city, [west, east])
}

/// `pid`'s Amani sits in `seat` with Emissary.
fn send_amani(g: &mut Game, pid: usize, seat: u32) {
    g.players[pid].governor_roster.insert(
        "amani".into(),
        GovernorState {
            city: Some(seat),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: ["emissary".into()].into_iter().collect(),
        },
    );
    g.sync_governor_cities(pid);
    assert!(g
        .established_governor_city(pid, crate::name!("amani"))
        .is_some());
}

fn claims(g: &Game, cid: u32) -> [f64; 3] {
    let city = &g.cities[&cid];
    let citizens = g.citizen_pressures(city.owner, city.pos, Some(cid)).2;
    let claims = g.claims_on_city(cid, citizens);
    [0, 1, 2].map(|pid| claims.get(&pid).copied().unwrap_or(0.0))
}

fn eleanor(g: &mut Game) {
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
        .insert(0, "LEADER_ELEANOR_FRANCE".into());
}

/// Three Writings in the Great Library of seat 0's city.
fn three_works(g: &mut Game, cid: u32) {
    let city = g.cities.get_mut(&cid).unwrap();
    let beside = (city.pos.0, city.pos.1 + 1);
    city.wonders.insert(crate::name!("great_library"), beside);
    city.buildings.push(crate::name!("palace"));
    for _ in 0..3 {
        g.grant_great_work(0, "writing", 1, "homer");
    }
}

#[cfg(any())]
fn amani_claims_a_free_city_with_the_loyalty_she_takes() {
    let (mut g, city, [west, _]) = between(6);
    g.revolt_to_free_cities(city, 0);
    let before = claims(&g, city);
    send_amani(&mut g, 0, west);
    let after = claims(&g, city);
    assert_eq!(after[0], before[0] + 2.0, "Emissary takes 2 a turn");
    assert_eq!(after[2], before[2]);
    // It goes on the city's tally each turn.
    let free_cities = g.cities[&city].owner;
    for _ in 0..2 {
        g.process_loyalty(free_cities);
    }
    let tally = &g.cities[&city].free_city_pressure;
    assert!((tally[&0] - 2.0 * after[0]).abs() < 1e-9, "{tally:?}");
    // A city she set free feels none of it.
    g.cities.get_mut(&city).unwrap().freed_by = Some(0);
    assert_eq!(claims(&g, city)[0], 0.0);
}

#[cfg(any())]
fn a_free_city_two_claim_alike_stays_free() {
    let (mut g, city, _) = between(6);
    g.revolt_to_free_cities(city, 0);
    let chosen = |g: &mut Game, tally: &[(usize, f64)]| {
        g.cities.get_mut(&city).unwrap().free_city_pressure = tally.iter().copied().collect();
        g.free_city_chooses(city)
    };
    assert_eq!(chosen(&mut g, &[]), None);
    assert_eq!(chosen(&mut g, &[(0, 5.0), (2, 5.0)]), None);
    assert_eq!(chosen(&mut g, &[(0, 5.0), (2, 6.0)]), Some(2));
    assert_eq!(chosen(&mut g, &[(0, 6.0), (1, 5.0), (2, 5.0)]), Some(0));
    assert_eq!(chosen(&mut g, &[(0, 5.0), (1, 5.0), (2, 7.0)]), Some(2));
    g.players[2].alive = false;
    assert_eq!(
        chosen(&mut g, &[(0, 5.0), (2, 5.0)]),
        Some(0),
        "a dead rival"
    );

    // Out of Loyalty and level, it is still a Free City a turn later.
    g.players[2].alive = true;
    let free_cities = g.cities[&city].owner;
    let press = |g: &mut Game, ahead: f64| {
        let level = claims(g, city);
        let it = g.cities.get_mut(&city).unwrap();
        it.loyalty = 0.5;
        it.pop = 1;
        // Whatever this turn adds, the two end level but for `ahead`.
        it.free_city_pressure = [(0, 50.0 + level[2] + ahead), (2, 50.0 + level[0])].into();
        g.process_loyalty(free_cities);
        g.cities[&city].owner
    };
    for cid in g.cities.keys().copied().collect::<Vec<_>>() {
        g.cities.get_mut(&cid).unwrap().pop = 20;
    }
    assert_eq!(press(&mut g, 0.0), free_cities);
    assert_eq!(press(&mut g, 1.0), 0);
}

#[cfg(any())]
fn eleanors_works_count_when_a_city_falls_to_her() {
    let (mut g, city, [west, east]) = between(6);
    eleanor(&mut g);
    // Her Citizens press a little less than her rival's.
    g.cities.get_mut(&west).unwrap().pop = 9;
    g.cities.get_mut(&east).unwrap().pop = 10;
    let before = claims(&g, city);
    assert!(
        before[0] < before[2] && before[2] < before[0] + 3.0,
        "{before:?}"
    );
    let owner_after_the_fall = |g: &Game| {
        let mut g = g.clone();
        let it = g.cities.get_mut(&city).unwrap();
        it.pop = 1;
        it.loyalty = 0.5;
        it.is_capital = false;
        g.process_loyalty(1);
        g.cities[&city].owner
    };
    assert!(g.players[owner_after_the_fall(&g)].is_free_city || owner_after_the_fall(&g) > 2);
    three_works(&mut g, west);
    assert_eq!(claims(&g, city)[0], before[0] + 3.0);
    assert_eq!(owner_after_the_fall(&g), 0);
}

/// `CITIZEN_IDENTITY_GREAT_WORK_RADIUS_CUTOFF` is 10, and 10 tiles are within it.
#[cfg(any())]
fn eleanors_works_reach_ten_tiles_and_only_those_she_has_met() {
    for (apart, reached) in [(10, 3.0), (11, 0.0)] {
        let (mut g, city, [west, _]) = between(apart);
        eleanor(&mut g);
        let before = g.city_loyalty_per_turn(&g.cities[&city]);
        three_works(&mut g, west);
        let taken = |g: &Game| before - g.city_loyalty_per_turn(&g.cities[&city]);
        assert_eq!(taken(&g), reached, "{apart} tiles");
        g.players[0].met.remove(&1);
        g.players[1].met.remove(&0);
        assert_eq!(taken(&g), 0.0, "strangers");
    }
}

#[cfg(any())]
fn a_cultural_allys_governor_and_works_take_no_loyalty() {
    let (mut g, city, [west, _]) = between(10);
    eleanor(&mut g);
    let loyalty = |g: &Game| g.city_loyalty_per_turn(&g.cities[&city]);
    let alone = loyalty(&g);
    send_amani(&mut g, 0, west);
    three_works(&mut g, west);
    assert_eq!(loyalty(&g), alone - 5.0);
    for (one, other) in [(0, 1), (1, 0)] {
        g.players[one].alliances.insert(
            other,
            AllianceState {
                kind: "cultural".into(),
                points: 0.0,
                level: 1,
                ends: g.turn + 20,
            },
        );
    }
    assert_eq!(loyalty(&g), alone);
    let ctx = g.loyalty_empire_ctx(1);
    let read = g.city_loyalty_per_turn_with_ctx(&g.cities[&city], Some(&ctx));
    assert_eq!(read, alone, "and so in one reading of the empire");
}
