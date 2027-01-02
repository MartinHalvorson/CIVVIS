use super::*;

/// The median empire of the game's AI on turn 100 of a six-player game, at Prince and
/// at Deity, from the recorded games.
const PRINCE_EMPIRE: Figures = Figures {
    score: 326.0,
    military: 220.0,
    cities: 6.0,
    techs: 26.0,
    production: Some(73.0),
    gold: 14.0,
    science: 47.0,
    culture: 34.0,
    diplomacy: 2.0,
    tourists: 0.0,
    space: 0.0,
    arrives: None,
};
const DEITY_EMPIRE: Figures = Figures {
    score: 610.0,
    military: 570.0,
    cities: 8.0,
    techs: 39.0,
    production: Some(262.0),
    gold: 97.0,
    science: 136.0,
    culture: 153.0,
    diplomacy: 3.0,
    tourists: 0.03,
    space: 0.0,
    arrives: None,
};

/// Ours with this empire, then five of the game's AI at `level` with theirs.
fn table_of(ours: Figures, level: usize, theirs: Figures) -> Vec<Seat> {
    let seat = |figures, level| Seat {
        figures: Some(figures),
        alive: true,
        level,
        ours: false,
        won: false,
    };
    let mut seats = vec![seat(ours, None)];
    seats.extend([seat(theirs, Some(level)); 5]);
    seats
}

/// An empire this many times as large.
fn times(of: Figures, size: f64) -> Figures {
    Figures {
        score: of.score * size,
        military: of.military * size,
        cities: (of.cities * size).ceil(),
        techs: of.techs,
        production: of.production.map(|production| production * size),
        gold: of.gold * size,
        science: of.science * size,
        culture: of.culture * size,
        ..of
    }
}

fn readings(turn: f64, seats: &[Seat]) -> Vec<Reading> {
    let table = table(turn, seats).unwrap();
    table.iter().map(|seat| seat.reading.unwrap()).collect()
}

#[test]
fn a_player_earns_credit_for_building_the_same_empire_without_bonuses() {
    let prince = readings(100.0, &table_of(PRINCE_EMPIRE, 4, PRINCE_EMPIRE));
    let deity = readings(100.0, &table_of(DEITY_EMPIRE, 8, DEITY_EMPIRE));
    assert!((prince[0].own - 1234.9).abs() < 1.0, "{:?}", prince[0]);
    assert!((deity[0].own - 2575.3).abs() < 1.0, "{:?}", deity[0]);
    // The game's AI has its level's rating, whatever it built.
    assert!(prince[1].rated && prince[1].own == 1000.0 && deity[1].own == 1944.0);
    assert_eq!(level_elo(2), (1000.0, "Prince"));
    assert_eq!(level_elo(9), (1944.0, "Deity"));
}

#[test]
fn the_reading_follows_the_board_and_ends_with_the_outcome() {
    let level = table_of(PRINCE_EMPIRE, 8, DEITY_EMPIRE);
    let behind = table(100.0, &level).unwrap();
    let total: f64 = behind.iter().map(|seat| seat.now).sum();
    assert!((total - 1.0).abs() < 1e-9);
    for seat in &behind {
        let reading = seat.reading.unwrap();
        assert!(reading.if_lost <= reading.own && reading.own < reading.if_won);
        assert!(reading.if_lost <= reading.elo && reading.elo <= reading.if_won);
    }
    let mut ahead = level.clone();
    ahead[1].figures = Some(PRINCE_EMPIRE);
    assert!(table(100.0, &ahead).unwrap()[0].now > behind[0].now);

    // A win is worth no less than the strongest player beaten, however small the empire.
    let mut won = level.clone();
    won[0].won = true;
    let end = readings(150.0, &won);
    assert!(end[0].elo >= 1944.0, "{:?}", end[0]);
    assert!(end[1..].iter().all(|seat| seat.elo <= seat.own));
    let mut lost = level;
    lost[3].won = true;
    let end = readings(150.0, &lost);
    assert!(end[0].elo <= end[0].own && end[3].elo > 1944.0);
    assert!((end[3].elo - end[3].if_won).abs() < 1e-9);
}

/// Our agent plays to win wherever it sits. A table of its own is even at Prince and
/// goes by the boards, where one against the game's AI is as good as won.
#[test]
fn a_rival_our_agent_plays_is_as_good_as_a_person() {
    let table_against = |ours: usize, mine: Figures, theirs: Figures| {
        let mut seats = table_of(mine, 4, theirs);
        for seat in &mut seats[1..=ours] {
            seat.ours = true;
        }
        table(100.0, &seats).unwrap()
    };
    let chance = |ours| table_against(ours, PRINCE_EMPIRE, PRINCE_EMPIRE)[0].now;
    assert!(chance(0) > 0.75 && (chance(5) - 1.0 / 6.0).abs() < 0.03);
    let falls: Vec<f64> = (0..=5).map(chance).collect();
    assert!(falls.windows(2).all(|pair| pair[0] > pair[1]), "{falls:?}");
    // The one the game's AI plays has the least, with the same board.
    let mixed = table_against(4, PRINCE_EMPIRE, PRINCE_EMPIRE);
    assert!(mixed[5].now < 0.05 && mixed[4].now > 0.15);
    // A better board still tells. Beating CIVVIS earns more than beating stock Prince.
    let better = table_against(5, DEITY_EMPIRE, PRINCE_EMPIRE);
    assert!(better[0].now > 0.6 && better[0].standing > better[1].standing);
    let won = |ours| {
        let table = table_against(ours, PRINCE_EMPIRE, PRINCE_EMPIRE);
        table[0].reading.unwrap().if_won
    };
    assert!(won(5) > won(0) && won(5) >= 2226.0);

    // Before a turn is played: even at Prince, and behind their bonuses above it.
    let start = |level, ours| {
        let mut seats = vec![(Some(level), ours); 9];
        seats.insert(0, (None, false));
        start(&seats).unwrap()
    };
    assert!(start(4, true)
        .iter()
        .all(|chance| (chance - 0.1).abs() < 1e-9));
    assert!(start(4, false)[0] > 0.8);
    for level in 5..=8 {
        assert!(start(level, true)[0] < start(level - 1, true)[0]);
        assert!(start(level, true)[0] < start(level, false)[0]);
    }
}

/// Playtest 12 (2026-12-30) was lost to an expedition six light years and one turn from
/// its goal, while the page gave the winner 3% and the person 88%.
#[test]
fn an_expedition_about_to_arrive_has_as_good_as_won() {
    let flying = |flights: &[(usize, f64)]| {
        let mut seats = table_of(DEITY_EMPIRE, 4, PRINCE_EMPIRE);
        for (at, turns) in flights {
            seats[*at].figures.as_mut().unwrap().arrives = Some(*turns);
        }
        let table = table(156.0, &seats).unwrap();
        let total: f64 = table.iter().map(|seat| seat.now).sum();
        assert!((total - 1.0).abs() < 1e-9, "{total}");
        table
    };
    let none = flying(&[]);
    assert!(none[0].now > 0.8 && none[3].now < 0.05);
    let near = flying(&[(3, 1.0)]);
    assert!((0.85..0.95).contains(&near[3].now), "{}", near[3].now);
    assert!(near[0].now < 0.12 && near[0].now > near[1].now && near[1].now > 0.0);
    assert!(near[3].standing > near[0].standing && near[0].standing < none[0].standing);
    let (lost, before) = (near[0].reading.unwrap(), none[0].reading.unwrap());
    assert!(
        lost.elo - lost.if_lost < 40.0 && lost.elo < before.elo,
        "{lost:?}"
    );
    // The nearer it is the surer, and one forty turns away says little.
    let chance: Vec<f64> = [0.0, 1.0, 5.0, 12.0, 40.0]
        .map(|turns| flying(&[(3, turns)])[3].now)
        .into();
    assert!(
        chance.windows(2).all(|pair| pair[0] > pair[1]),
        "{chance:?}"
    );
    assert!(chance[0] <= 0.995 && chance[4] < 0.05);
    // The first of two has it, and two that arrive together share it.
    let race = flying(&[(3, 1.0), (4, 9.0)]);
    assert!((race[3].now - near[3].now).abs() < 0.01);
    let level = flying(&[(3, 4.0), (4, 4.0)]);
    assert!((level[3].now - level[4].now).abs() < 1e-9 && level[3].now > 0.3);
    // One that is out of the game flies nowhere, and a won game is won.
    let mut seats = table_of(DEITY_EMPIRE, 4, PRINCE_EMPIRE);
    seats[3].figures.as_mut().unwrap().arrives = Some(1.0);
    seats[0].won = true;
    assert!((table(156.0, &seats).unwrap()[0].now - 1.0).abs() < 1e-9);
    seats[0].won = false;
    seats[3].alive = false;
    assert_eq!(table(156.0, &seats).unwrap()[3].now, 0.0);
}

/// The launch of the only rival met says nothing about the four others, so nobody else
/// gains by it, and the nearer it is to arriving the less they have left.
#[test]
fn a_launch_by_the_only_rival_met_helps_nobody_else() {
    let at = |turn: f64, arrives: Option<f64>| {
        let mut seats = table_of(DEITY_EMPIRE, 4, PRINCE_EMPIRE);
        for seat in &mut seats[1..] {
            seat.ours = true;
        }
        for seat in &mut seats[2..] {
            seat.figures = None;
        }
        seats[1].figures.as_mut().unwrap().arrives = arrives;
        let table = table(turn, &seats).unwrap();
        let total: f64 = table.iter().map(|seat| seat.now).sum();
        assert!((total - 1.0).abs() < 1e-9, "{total}");
        table
    };
    for turn in [12.0, 60.0, 156.0] {
        let mut last = at(turn, None);
        for left in [50.0, 10.0, 1.0] {
            let next = at(turn, Some(left));
            let (before, after) = (last[0].reading.unwrap(), next[0].reading.unwrap());
            assert!(after.elo <= before.elo, "turn {turn}, {left} to go");
            assert!(next[0].now < last[0].now && next[2].now < last[2].now);
            last = next;
        }
        assert!(last[1].now > 0.85, "{}", last[1].now);
    }
}

#[test]
fn nobody_is_read_before_there_is_something_to_read() {
    let mut seats = table_of(PRINCE_EMPIRE, 6, PRINCE_EMPIRE);
    assert!(table(9.0, &seats).is_none());
    // Nobody met yet: only what our own empire suggests, and no reading of them.
    for rival in &mut seats[1..] {
        rival.figures = None;
    }
    let alone = table(30.0, &seats).unwrap();
    let ours = alone[0].reading.unwrap();
    assert!((ours.elo - ours.own).abs() < 30.0, "{ours:?}");
    assert!(alone[1..].iter().all(|seat| seat.reading.is_none()));
    // One of them met: the others are taken to be like it.
    seats[1].figures = Some(DEITY_EMPIRE);
    let one = table(100.0, &seats).unwrap();
    assert!(one[1].reading.is_some() && one[2].reading.is_none());
    assert!((one[1].now - one[2].now).abs() < 1e-9);
    // Two of ours, or none, is another game.
    seats[1].level = None;
    assert!(table(100.0, &seats).is_none());
}

#[test]
fn a_rival_out_of_the_game_is_behind_everybody() {
    let mut seats = table_of(PRINCE_EMPIRE, 8, DEITY_EMPIRE);
    let before = table(100.0, &seats).unwrap();
    seats[1].alive = false;
    seats[1].figures = None;
    let after = table(100.0, &seats).unwrap();
    assert_eq!(after[1].now, 0.0);
    let (out, ours) = (after[1].reading.unwrap(), after[0].reading.unwrap());
    assert!((out.elo - out.if_lost).abs() < 1e-6 && out.elo < out.own);
    assert!(ours.elo > before[0].reading.unwrap().elo);

    // Even with no living contact, eliminate only the fallen seat from the odds.
    for seat in &mut seats[2..] {
        seat.figures = None;
    }
    let partial = table(100.0, &seats).unwrap();
    assert_eq!(partial[1].now, 0.0);
    assert!(partial[0].now > partial[0].start);
    assert!((partial.iter().map(|seat| seat.now).sum::<f64>() - 1.0).abs() < 1e-9);
}

/// A small neighbour's fall makes nobody else look stronger, and it remains known.
#[test]
fn no_fall_of_a_rival_lowers_the_reading() {
    for turn in [12.0, 60.0, 100.0, 160.0] {
        for met in [1, 2, 4, 5] {
            for (mine, size) in [(1.0, 0.05), (1.0, 0.3), (1.0, 2.0), (0.4, 0.3), (2.0, 1.0)] {
                let mut seats = table_of(times(PRINCE_EMPIRE, mine), 4, PRINCE_EMPIRE);
                seats[1].figures = Some(times(PRINCE_EMPIRE, size));
                for seat in &mut seats[met + 1..] {
                    seat.figures = None;
                }
                let before = table(turn, &seats).unwrap()[0];
                seats[1].alive = false;
                seats[1].figures = None;
                let after = table(turn, &seats).unwrap()[0];
                let case = format!("turn {turn}, {met} met, {mine} against {size}");
                assert!(after.now >= before.now, "{case}");
                let (before, after) = (before.reading.unwrap(), after.reading.unwrap());
                assert!(after.elo >= before.elo, "{case}: {before:?} {after:?}");
            }
        }
    }
}

/// Nobody learns their place among the losers at the end, so the rating after a defeat is
/// the one the page gave for it, and never above the last one.
#[test]
fn a_defeat_is_worth_what_the_page_said() {
    for turn in [12.0, 60.0, 156.0] {
        for mine in [0.3, 1.0, 1.5, 4.0] {
            for arrives in [None, Some(1.0)] {
                let mut seats = table_of(times(PRINCE_EMPIRE, mine), 5, PRINCE_EMPIRE);
                seats[3].figures.as_mut().unwrap().arrives = arrives;
                let page = readings(turn, &seats);
                seats[3].won = true;
                let end = readings(turn, &seats);
                for at in [0, 1, 2, 4, 5] {
                    assert!((end[at].elo - page[at].if_lost).abs() < 1e-9);
                    assert!(end[at].elo <= page[at].elo, "{:?}", end[at]);
                }
                assert!((end[3].elo - page[3].if_won).abs() < 1e-9);
                // And so it is for the player out of the game before anybody wins it.
                seats[3].won = false;
                seats[0].alive = false;
                let out = table(turn, &seats).unwrap()[0];
                assert!(out.now == 0.0 && (out.reading.unwrap().elo - end[0].elo).abs() < 1e-9);
            }
        }
    }
}

/// Before a turn is played our agent has the chance its record at that level gives it,
/// and the AIs share the rest.
#[test]
fn a_game_starts_at_what_our_agent_won_at_that_level() {
    let table = |level, rivals| {
        let mut seats = vec![(Some(level), false); rivals];
        seats.insert(0, (None, false));
        start(&seats).unwrap()
    };
    // Won with six players, of the recorded games: 88% at Prince, 22% at Deity.
    assert!((table(4, 5)[0] - 0.88).abs() < 0.06);
    assert!((table(8, 5)[0] - 0.22).abs() < 0.03);
    for rivals in 1..12 {
        let ladder: Vec<f64> = (4..=8).map(|level| table(level, rivals)[0]).collect();
        assert!(
            ladder.windows(2).all(|pair| pair[0] > pair[1]),
            "{ladder:?}"
        );
        let deity = table(8, rivals);
        assert!((deity.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(deity[1..].iter().all(|chance| *chance == deity[1]));
    }
    // A level outside the ladder has the nearest one's, and two of ours is no such game.
    assert_eq!(table(1, 5), table(4, 5));
    let person = (None, false);
    assert!(start(&[person, person, (Some(8), false)]).is_none() && start(&[person]).is_none());
}

#[test]
fn same_turn_37_as_the_in_game_report() {
    let player = Figures {
        score: 128.0,
        military: 200.0,
        cities: 6.0,
        techs: 13.0,
        production: Some(48.0),
        gold: 21.0,
        science: 25.0,
        culture: 18.0,
        ..Figures::default()
    };
    let neighbour = Figures {
        score: 63.0,
        military: 110.0,
        cities: 2.0,
        techs: 8.0,
        gold: 7.0,
        science: 8.0,
        culture: 4.0,
        ..Figures::default()
    };
    let mut seats = table_of(player, 4, neighbour);
    for (i, seat) in seats.iter_mut().enumerate().skip(1) {
        seat.ours = true;
        if i > 1 {
            seat.figures = None;
        }
    }
    let rules = VictoryConditions {
        diplomatic: false,
        ..VictoryConditions::default()
    };
    let forecast = table_with_victories(37.0, &seats, rules).unwrap();
    let me = forecast[0].reading.unwrap();
    assert!((me.elo - 2288.973).abs() < 0.01, "{me:?}");
    assert!((me.if_won - 2436.741).abs() < 0.01);
    assert!((me.if_lost - 2115.120).abs() < 0.01);
    assert!((forecast[0].now - 0.540553).abs() < 0.00001);
    assert_eq!(forecast[1].reading.unwrap().own, 2012.0);
    assert!(forecast[2].reading.is_none());
}
