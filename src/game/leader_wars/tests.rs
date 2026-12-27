use super::*;

/// Three seats on flat grass, a city each. Everyone has met. Seat 0 plays
/// `civ`, under `leader` where the board observed one.
fn board(civ: &str, leader: Option<&str>) -> (Game, [u32; 3]) {
    let mut g = Game::new_full(3, 60, 24, 77_310, 200, 0, false);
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
        for other in (0..3).filter(|other| *other != pid) {
            g.players[pid].met.insert(other);
        }
    }
    if let Some(leader) = leader {
        Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
            .insert(0, leader.to_string());
    }
    g.turn = 50;
    (g, ids)
}

fn war(g: &mut Game, pid: usize, other: usize, casus_belli: &str) {
    g.start_war(pid, other, casus_belli_profile(casus_belli).unwrap(), None)
        .unwrap();
}

/// What each of the twelve turns from the declaration on reads.
fn days(g: &mut Game, read: impl Fn(&Game) -> f64) -> Vec<f64> {
    let first = g.turn;
    (0..12)
        .map(|day| {
            g.turn = first + day;
            read(g)
        })
        .collect()
}

fn from_the_next_turn(plain: f64, bonus: f64) -> Vec<f64> {
    let mut want = vec![plain + bonus; 12];
    want[0] = plain;
    want[11] = plain;
    want
}

#[cfg(any())]
fn cyrus_is_faster_for_ten_turns_after_a_surprise_war() {
    for (leader, bonus) in [
        (None, 2.0),
        (Some("LEADER_CYRUS"), 2.0),
        (Some("LEADER_NADER_SHAH"), 0.0),
    ] {
        let (mut g, _) = board("Persia", leader);
        let units = ["warrior", "trader", "builder"].map(|kind| g.spawn_unit(kind, 0, (12, 14)));
        let theirs = g.spawn_unit("warrior", 1, (18, 14));
        let plain = units.map(|unit| g.unit_max_moves(unit));
        g.do_declare_war(0, 1).unwrap();
        for (unit, plain) in units.into_iter().zip(plain) {
            g.turn = 50;
            assert_eq!(
                days(&mut g, |g| g.unit_max_moves(unit)),
                from_the_next_turn(plain, bonus),
                "{leader:?}"
            );
        }
        g.turn = 55;
        assert_eq!(g.unit_max_moves(theirs), 2.0);
        assert_eq!(g.leader_war_production_pct(0), 0.0);
    }
    // Neither another kind of war nor one declared on him counts.
    let (mut g, _) = board("Persia", None);
    let warrior = g.spawn_unit("warrior", 0, (12, 14));
    war(&mut g, 0, 1, "formal_war");
    war(&mut g, 2, 0, "surprise_war");
    g.turn = 55;
    assert_eq!(g.unit_max_moves(warrior), 2.0);
}

#[cfg(any())]
fn declaring_a_surprise_war_costs_cyrus_a_formal_wars_grievances() {
    let charged = |leader: Option<&str>, casus_belli: &str| {
        let (mut g, ids) = board("Persia", leader);
        // Not his enemy's last city, which has a price of its own.
        g.place_city(1, (22, 12), None);
        war(&mut g, 0, 1, casus_belli);
        let declared = g.players[1].grievances[&0];
        g.capture_city(ids[1], 0);
        g.do_keep_city(0, ids[1]).unwrap();
        (declared, g.cities[&ids[1]].occupation_grievance.unwrap())
    };
    let nader = Some("LEADER_NADER_SHAH");
    let formal = charged(None, "formal_war");
    assert_eq!(formal.0, 100.0);
    assert!(formal.1 > 0.0);
    // The cap is on the declaration alone. His cities cost a Surprise War's price.
    let surprise = (formal.0, 1.5 * formal.1);
    assert_eq!(charged(None, "surprise_war"), surprise);
    assert_eq!(charged(Some("LEADER_CYRUS"), "surprise_war"), surprise);
    assert_eq!(
        charged(nader, "surprise_war"),
        (1.5 * formal.0, 1.5 * formal.1)
    );
    // It lowers a price and raises none.
    assert_eq!(
        charged(None, "golden_age_war"),
        charged(nader, "golden_age_war")
    );
    // His enemy's own Surprise War costs what anybody's does.
    let (mut g, _) = board("Persia", None);
    war(&mut g, 1, 0, "surprise_war");
    assert_eq!(g.players[0].grievances[&1], 150.0);
}

/// Two of the attacker's cities, and any city of the other's within ten tiles of each.
#[cfg(any())]
fn a_war_of_expansion_counts_the_attackers_cities_alone() {
    let (mut g, _) = board("India", None);
    let open = |g: &Game| [(0, 1), (1, 0)].map(|(a, b)| g.territorial_war_available(a, b));
    assert_eq!(open(&g), [false, false]);
    g.place_city(0, (10, 17), None);
    assert_eq!(open(&g), [true, false]);
    g.place_city(1, (16, 17), None);
    assert_eq!(open(&g), [true, true]);
}

#[cfg(any())]
fn chandragupta_can_expand_with_military_training() {
    let chandragupta = Some("LEADER_CHANDRAGUPTA");
    for (leader, civic, open) in [
        (chandragupta, "military_training", true),
        (chandragupta, "mobilization", false),
        (None, "military_training", false),
        (None, "mobilization", true),
    ] {
        let (mut g, _) = board("India", leader);
        // Two cities on each side within ten tiles of two of the other's.
        g.place_city(0, (10, 17), None);
        g.place_city(1, (16, 17), None);
        g.do_denounce(0, 1).unwrap();
        g.turn += 6;
        assert!(!g.casus_belli_available(0, 1, "territorial_war"));
        g.players[0].civics.insert(Name::new(civic));
        assert_eq!(
            g.casus_belli_available(0, 1, "territorial_war"),
            open,
            "{leader:?} with {civic}"
        );
    }
}

#[cfg(any())]
fn a_surprise_attack_on_a_city_state_earns_nothing() {
    let (mut g, _) = board("Persia", None);
    g.players[1].is_minor = true;
    let warrior = g.spawn_unit("warrior", 0, (12, 14));
    war(&mut g, 0, 1, "surprise_war");
    g.turn = 55;
    assert_eq!(g.unit_max_moves(warrior), 2.0);
}

#[cfg(any())]
fn chandragupta_is_faster_and_stronger_after_a_territorial_war() {
    let chandragupta = Some("LEADER_CHANDRAGUPTA");
    for (leader, casus_belli, counts) in [
        (chandragupta, "territorial_war", true),
        (chandragupta, "surprise_war", false),
        (None, "territorial_war", false),
    ] {
        let (mut g, _) = board("India", leader);
        let warrior = g.spawn_unit("warrior", 0, (12, 14));
        let strength = g.leader_unit_strength(&g.units[&warrior]);
        war(&mut g, 0, 1, casus_belli);
        let times = if counts { 1.0 } else { 0.0 };
        assert_eq!(
            days(&mut g, |g| g.unit_max_moves(warrior)),
            from_the_next_turn(2.0, 2.0 * times),
        );
        g.turn = 50;
        let mut want = vec![strength + 5.0 * times; 12];
        want[11] = strength;
        assert_eq!(
            days(&mut g, |g| g.leader_unit_strength(&g.units[&warrior])),
            want
        );
    }
}

#[cfg(any())]
fn robert_moves_and_builds_faster_after_a_liberation_war() {
    let (mut g, [home, ..]) = board("Scotland", None);
    let warrior = g.spawn_unit("warrior", 0, (12, 14));
    let plain = g.city_yields(home).production;
    war(&mut g, 0, 1, "liberation_war");
    assert_eq!(
        days(&mut g, |g| g.unit_max_moves(warrior)),
        from_the_next_turn(2.0, 2.0)
    );
    g.turn = 55;
    assert!(g.city_yields(home).production > 1.7 * plain);
}

#[cfg(any())]
fn an_attack_on_curtin_doubles_production_for_ten_turns() {
    let (mut g, [home, theirs, _]) = board("Australia", None);
    let plain = g.city_yields(home).production;
    let egypt = g.city_yields(theirs).production;
    assert!(plain > 0.0);
    // His own attack is not one on him.
    war(&mut g, 0, 2, "surprise_war");
    assert_eq!(g.leader_war_production_pct(0), 0.0);
    war(&mut g, 1, 0, "surprise_war");
    let mut want = vec![100.0; 12];
    want[11] = 0.0;
    assert_eq!(days(&mut g, |g| g.leader_war_production_pct(0)), want);
    let after = g.city_yields(home).production;
    g.turn = 60;
    let during = g.city_yields(home).production;
    assert!(during > 1.7 * after, "{during} against {after}");
    assert_eq!(g.city_yields(theirs).production, egypt);
    let warrior = g.spawn_unit("warrior", 0, (12, 14));
    assert_eq!(g.unit_max_moves(warrior), 2.0);
}

#[cfg(any())]
fn an_ally_who_answers_curtins_attack_counts_as_an_attack_on_him() {
    let (mut g, _) = board("Australia", None);
    for (one, other) in [(1, 2), (2, 1)] {
        g.players[one].alliances.insert(
            other,
            AllianceState {
                kind: "military".to_string(),
                points: 0.0,
                level: 1,
                ends: 200,
            },
        );
    }
    war(&mut g, 0, 1, "surprise_war");
    assert!(g.is_at_war(0, 2));
    assert_eq!(g.leader_war_production_pct(0), 100.0);
}

#[cfg(any())]
fn a_second_attack_makes_the_ten_turns_end_later_and_adds_nothing() {
    let (mut g, _) = board("Australia", None);
    war(&mut g, 1, 0, "surprise_war");
    g.turn = 56;
    war(&mut g, 2, 0, "surprise_war");
    g.turn = 66;
    assert_eq!(g.leader_war_production_pct(0), 100.0);
    g.turn = 67;
    assert_eq!(g.leader_war_production_pct(0), 0.0);
}

#[cfg(any())]
fn a_city_curtin_frees_starts_the_ten_turns() {
    let (mut g, [_, _, city]) = board("Australia", None);
    // Seat 1 kept a city of seat 2's, and Curtin has just taken it.
    g.place_city(2, (46, 12), None);
    g.capture_city(city, 1);
    g.do_keep_city(1, city).unwrap();
    war(&mut g, 0, 1, "surprise_war");
    g.capture_city(city, 0);
    assert_eq!(g.leader_war_production_pct(0), 0.0);
    g.do_liberate_city(0, city).unwrap();
    assert_eq!(g.leader_war_production_pct(0), 100.0);
}

/// Better Balanced Game takes the turns after an attack from him and halves
/// what a liberation is worth.
#[cfg(any())]
fn in_the_league_curtin_has_only_a_liberation_and_half_of_it() {
    let (mut g, [_, _, city]) = board("Australia", None);
    g.rules = Rules::better_balanced_game();
    g.place_city(2, (46, 12), None);
    g.capture_city(city, 1);
    g.do_keep_city(1, city).unwrap();
    war(&mut g, 1, 0, "surprise_war");
    g.turn += 1;
    assert_eq!(g.leader_war_production_pct(0), 0.0);
    g.capture_city(city, 0);
    g.do_liberate_city(0, city).unwrap();
    assert_eq!(g.leader_war_production_pct(0), 50.0);
}

#[cfg(any())]
fn a_save_keeps_the_ten_turns() {
    let (mut g, _) = board("Persia", None);
    let warrior = g.spawn_unit("warrior", 0, (12, 14));
    g.do_declare_war(0, 1).unwrap();
    g.turn = 55;
    let saved = serde_json::to_string(&g).unwrap();
    let restored: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.unit_max_moves(warrior), 4.0);
}

#[cfg(any())]
fn robert_can_liberate_with_defensive_tactics() {
    for (civ, civic, open) in [
        ("Scotland", "defensive_tactics", true),
        ("Scotland", "diplomatic_service", false),
        ("Rome", "defensive_tactics", false),
        ("Rome", "diplomatic_service", true),
    ] {
        let (mut g, _) = board(civ, None);
        // Egypt holds a city of Sumeria, a friend of seat 0.
        let taken = g.place_city(2, (30, 12), None);
        g.cities.get_mut(&taken).unwrap().owner = 1;
        g.players[0].friends_until.insert(2, 200);
        g.do_denounce(0, 1).unwrap();
        g.turn += 6;
        assert!(!g.casus_belli_available(0, 1, "liberation_war"));
        g.players[0].civics.insert(Name::new(civic));
        assert_eq!(
            g.casus_belli_available(0, 1, "liberation_war"),
            open,
            "{civ} with {civic}"
        );
    }
}
