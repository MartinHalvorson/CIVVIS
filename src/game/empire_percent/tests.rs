use super::*;

/// Player 0 with two cities, of which it is Suzerain of `states`.
fn seat(civ: &str, states: &[&str]) -> Game {
    let mut g = Game::new_full(2, 60, 24, 94_911, 200, 0, false);
    let units: Vec<u32> = g.units.keys().copied().collect();
    for unit in units {
        g.remove_unit(unit);
    }
    g.players[0].civ = civ.to_string();
    let land: Vec<Pos> = g
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| g.rules.is_passable(tile) && !g.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .collect();
    let first = land[0];
    let second = *land.iter().find(|pos| g.wdist(first, **pos) >= 6).unwrap();
    for pos in [first, second] {
        g.found_city_for(0, pos, None);
    }
    for state in states {
        let id = g.players.len();
        g.players.push(Player::new(id, state, true));
        g.players[0].envoys.push((id, 3));
        assert_eq!(g.suzerain_of(id), Some(0));
    }
    g
}

fn cities(g: &Game) -> Yields {
    let mut sum = Yields::default();
    for city in g.player_city_ids(0) {
        sum.add(g.city_yields(city));
    }
    sum
}

/// Science and Culture on the top bar.
fn shown(g: &Game) -> (f64, f64) {
    let (cities, extras) = (cities(g), g.player_yield_extras(0));
    (
        cities.science + extras.science,
        cities.culture + extras.culture,
    )
}

fn close(left: f64, right: f64) {
    assert!((left - right).abs() < 1e-9, "{left} is not {right}");
}

#[cfg(any())]
fn each_percentage_multiplies_the_empire_and_leaves_the_cities_alone() {
    let states = ["Muscat", "Fez", "Hunza"];
    for (civ, card, science, culture) in [
        ("Rome", None, 1.0, 1.0),
        ("Rome", Some("international_space_agency"), 1.15, 1.0),
        ("Rome", Some("collective_activism"), 1.0, 1.15),
        ("Greece", None, 1.0, 1.15),
        ("Greece", Some("collective_activism"), 1.0, 1.3),
    ] {
        let mut g = seat(civ, &states);
        let before = cities(&g);
        assert!(before.science > 0.0 && before.culture > 0.0);
        g.players[0].policies.extend(card.map(Name::new));
        g.board_written();
        let after = cities(&g);
        assert_eq!(
            (after.science, after.culture),
            (before.science, before.culture),
            "{civ} {card:?}: no line of a city's ledger"
        );
        close(shown(&g).0, before.science * science);
        close(shown(&g).1, before.culture * culture);
    }
}

/// civvis-20261223T054123Z, turn 142: 130.1 from cities and 10 from Raj at 30%.
#[cfg(any())]
fn the_percentage_counts_raj_too() {
    let mut g = seat("Greece", &["Muscat", "Fez"]);
    g.players[0].policies.insert(crate::name!("raj"));
    g.board_written();
    let cities = cities(&g);
    close(shown(&g).0, cities.science + 4.0);
    close(shown(&g).1, (cities.culture + 4.0) * 1.1);
}

#[cfg(any())]
fn antananarivo_pays_two_percent_a_great_person_up_to_thirty() {
    for (people, percent) in [(0, 0.0), (1, 2.0), (7, 14.0), (15, 30.0), (19, 30.0)] {
        let mut g = seat("Rome", &["Antananarivo"]);
        let roster: Vec<_> = g.rules.great_people.keys().take(people).copied().collect();
        g.players[0]
            .great_people
            .extend(roster.into_iter().map(Into::into));
        g.board_written();
        close(shown(&g).1, cities(&g).culture * (1.0 + percent / 100.0));
        close(shown(&g).0, cities(&g).science);
    }
}

/// Gorgo leads the same Greece without the percentage, so a turn of hers and
/// one of Pericles's differ by it alone.
#[cfg(any())]
fn a_turn_banks_the_percentage() {
    let banked = |leader: &str| {
        let mut g = seat("Greece", &["Muscat", "Fez", "Hunza"]);
        let observed = &mut Arc::make_mut(&mut g.host).observed_leader_types;
        Arc::make_mut(observed).insert(0, leader.to_string());
        g.players[0].policies.insert(crate::name!("raj"));
        g.board_written();
        g.current = 0;
        while g.chronicle.turn_stats.iter().all(|row| row.player != 0) {
            let pid = g.current;
            g.apply(pid, &Action::EndTurn).unwrap();
        }
        let rows = &g.chronicle.turn_stats;
        let row = rows.iter().find(|row| row.player == 0).unwrap();
        (f64::from(row.science), f64::from(row.culture))
    };
    let (gorgo, pericles) = (banked("LEADER_GORGO"), banked("LEADER_PERICLES"));
    assert!(gorgo.1 > 6.0, "Raj's Culture and the cities': {gorgo:?}");
    assert!((pericles.0 - gorgo.0).abs() < 1e-3);
    assert!(
        (pericles.1 - gorgo.1 * 1.15).abs() < 1e-3,
        "{pericles:?} {gorgo:?}"
    );
}

#[cfg(any())]
fn a_rivals_public_culture_carries_the_percentage() {
    let mut g = seat("Greece", &["Muscat", "Fez"]);
    g.record_contact(0, 1);
    let (science, culture) = g.public_science_and_culture(0);
    let (own_science, own_culture) = shown(&g);
    close(science, own_science);
    close(culture, own_culture);
    assert!(culture > cities(&g).culture);
    let view = g.player_decision_view(1);
    let seen = view.public_science_and_culture(0);
    let told = &view.observed_yield_adjustments[&0];
    close(seen.1 + told.culture, culture);
}
