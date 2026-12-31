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
        won: false,
    };
    let mut seats = vec![seat(ours, None)];
    seats.extend([seat(theirs, Some(level)); 5]);
    seats
}

fn readings(turn: f64, seats: &[Seat]) -> Vec<Reading> {
    let table = table(turn, seats).unwrap();
    table.iter().map(|seat| seat.reading.unwrap()).collect()
}

#[test]
fn an_empire_reads_as_the_level_that_builds_one_like_it() {
    let prince = readings(100.0, &table_of(PRINCE_EMPIRE, 4, PRINCE_EMPIRE));
    let deity = readings(100.0, &table_of(DEITY_EMPIRE, 8, DEITY_EMPIRE));
    assert!((prince[0].own - 1000.0).abs() < 120.0, "{:?}", prince[0]);
    assert!((deity[0].own - 1944.0).abs() < 120.0, "{:?}", deity[0]);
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
}

/// Before a turn is played our agent has the chance its record at that level gives it,
/// and the AIs share the rest.
#[test]
fn a_game_starts_at_what_our_agent_won_at_that_level() {
    let table = |level, rivals| {
        let mut levels = vec![Some(level); rivals];
        levels.insert(0, None);
        start(&levels).unwrap()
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
    assert!(start(&[None, None, Some(8)]).is_none() && start(&[None]).is_none());
}
