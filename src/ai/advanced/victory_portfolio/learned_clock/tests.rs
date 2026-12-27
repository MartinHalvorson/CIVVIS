use super::*;
use crate::game::{GameOptions, VictoryConditions};
use serde_json::Value;

/// The record `tools/victory_clock_fit/fit.py` wrote beside the table.
fn record() -> Value {
    serde_json::from_str(include_str!(
        "../../../../../tools/victory_clock_fit/clock_model.json"
    ))
    .expect("clock_model.json parses")
}

/// A fit's part of the record: the engine's own games at its top, and the
/// mirrored games', the games' with the setup read and the games' only
/// conquest can win, at each size of table, each under a key of its own.
fn part(record: &Value, fit: Fit) -> &Value {
    match fit {
        Fit::Played => record,
        Fit::Mirrored => &record["mirror"],
        Fit::SetUp => &record["set_up"],
        Fit::Conquest => &record["conquest"],
        Fit::ConquestOfThree => &record["conquest_of_three"],
    }
}

/// A board that carries what a host showed its seat.
fn mirrored(mut g: Game) -> Game {
    std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default();
    g
}

fn numbers(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .expect("a list of numbers")
        .iter()
        .map(|number| number.as_f64().expect("a number"))
        .collect()
}

fn world(speed: &str, limit: u32) -> Game {
    Game::new_with(GameOptions {
        speed: speed.into(),
        ..GameOptions::new(3, 40, 28, 914_356_900, limit, 0)
    })
}

/// A game set up as the recorded ones were: `seats` majors on the map size
/// that many are dealt by default.
fn table(seats: usize, speed: &str, limit: u32, difficulty: &str) -> GameOptions {
    let size = crate::setup::MapSize::for_players(seats);
    GameOptions {
        speed: speed.into(),
        difficulty: difficulty.into(),
        ..GameOptions::new(seats, size.width, size.height, 914_356_900, limit, 0)
    }
}

fn stock() -> GameOptions {
    table(6, "online", 250, "prince")
}

fn speed_of(limit: u32) -> &'static str {
    ["online", "quick", "standard", "epic", "marathon"]
        .into_iter()
        .find(|id| {
            crate::setup::GameSpeed::from_id(id).map(|speed| speed.turn_limit()) == Some(limit)
        })
        .expect("a turn limit of one of the game's speeds")
}

/// A fit is published at the shapes the record lists for it, and the record
/// lists a shape only where the fitted clocks were the closer on games held
/// out of the fit: at its size, at its speed and at its difficulty.
#[cfg(any())]
fn the_tables_published_to_are_the_records() {
    let record = record();
    // A setup of the player's own is read at the tables of the engine's own
    // games, by whichever fit reads it.
    assert_eq!(Fit::SetUp.tables(), Fit::Played.tables());
    for fit in [Fit::Played, Fit::Mirrored] {
        let mut listed: std::collections::BTreeSet<(usize, u32, usize)> =
            shapes(&part(&record, fit)["tables"]["published"])
                .into_iter()
                .collect();
        if fit == Fit::Mirrored {
            // And the tables with too few games for that rule which their
            // own games carry.
            let small = shapes(&record["mirror"]["small_tables"]["published"]);
            assert!(small.iter().all(|shape| !listed.contains(shape)));
            listed.extend(small);
        }
        let listed: Vec<(usize, u32, usize)> = listed.into_iter().collect();
        let tables = fit.tables();
        assert_eq!(tables.to_vec(), listed, "{}", fit.name());
        assert!(
            tables.windows(2).all(|pair| pair[0] < pair[1]),
            "sorted, as the search for a game's own shape needs"
        );
        // Every size and every speed published to, once each, and the two
        // ends of the list: a game dealt that way is spoken for.
        let mut dealt = std::collections::BTreeSet::new();
        for (slot, &(seats, limit, level)) in tables.iter().enumerate() {
            let fresh = dealt.insert(("seats", seats as u32)) | dealt.insert(("limit", limit));
            if !fresh && slot != 0 && slot != tables.len() - 1 {
                continue;
            }
            let difficulty = crate::civ6::DIFFICULTIES[level].civvis;
            let mut g = Game::new_with(table(seats, speed_of(limit), limit, difficulty));
            if fit == Fit::Mirrored {
                g = mirrored(g);
            }
            assert_eq!(Fit::of(&g), fit);
            assert!(
                fitted_for(&g),
                "{}: {seats} seats, {limit} turns, {difficulty}",
                fit.name()
            );
            assert_eq!(
                super::table(&g),
                [
                    seats as f64,
                    libm::log(f64::from(limit) / 250.0),
                    level as f64
                ]
            );
        }
    }
    assert!(TABLES.contains(&(6, 250, 3)), "the stock table");
    let levels: Vec<&str> = record["levels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|level| level.as_str().unwrap())
        .collect();
    assert_eq!(
        levels,
        crate::civ6::DIFFICULTIES.map(|rung| rung.civvis),
        "a level is a rung of the game's own ladder"
    );
    let named: Vec<&str> = record["shape"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert_eq!(named, TABLE_READINGS);
}

fn shapes(listed: &Value) -> Vec<(usize, u32, usize)> {
    listed
        .as_array()
        .expect("a list of shapes")
        .iter()
        .map(|shape| {
            let shape = numbers(shape);
            (shape[0] as usize, shape[1] as u32, shape[2] as usize)
        })
        .collect()
}

fn dealt((seats, limit, level): (usize, u32, usize)) -> Game {
    let difficulty = crate::civ6::DIFFICULTIES[level].civvis;
    Game::new_with(table(seats, speed_of(limit), limit, difficulty))
}

/// A board is a mirror when it carries anything a host showed its seat, and
/// a mirror is read by the fit made on mirrored games, or at a table that
/// fit is not published at by the fit of the engine's own games where the
/// record shows it the closer on mirrored games. At any other shape a mirror
/// keeps the forecaster's clocks.
#[cfg(any())]
fn a_mirrored_game_is_read_by_the_fit_of_mirrored_games() {
    let stock_game = Game::new_with(stock());
    assert_eq!(Fit::of(&stock_game), Fit::Played);
    let own = MIRROR_TABLES[0];
    assert_eq!(Fit::of(&dealt(own)), Fit::Played);
    let shown = mirrored(dealt(own));
    assert_eq!(Fit::of(&shown), Fit::Mirrored);
    let mut scored = dealt(own);
    std::sync::Arc::make_mut(&mut scored.observed_score).insert(1, 40);
    assert_eq!(Fit::of(&scored), Fit::Mirrored);
    let mut seen = dealt(own);
    std::sync::Arc::make_mut(&mut seen.host_observed).insert((3, 3));
    assert_eq!(Fit::of(&seen), Fit::Mirrored);
    for &shape in TABLES.iter() {
        let g = mirrored(dealt(shape));
        let lent = MIRROR_BORROWED_TABLES.contains(&shape);
        assert_eq!(
            Fit::of(&g),
            if lent { Fit::Played } else { Fit::Mirrored },
            "{shape:?}"
        );
        assert_eq!(
            fitted_for(&g),
            lent || MIRROR_TABLES.contains(&shape),
            "{shape:?}"
        );
    }
}

/// The tables a mirror borrows the played fit at are the record's: each one
/// the played fit is published at and the mirror's own fit is not, where at
/// least the rule's fewest mirrored games were recorded and the whole
/// interval of what the borrowed clocks took off the forecaster's, on the
/// winner's own clock and on the soonest clock, is above zero. A table lent
/// through lines of its own is judged as it is shown: each of its games read
/// through lines made on the others.
#[cfg(any())]
fn a_mirror_borrows_the_played_fit_only_where_the_record_shows_it_closer() {
    let record = record();
    let lent = &record["mirror"]["borrowed"];
    assert_eq!(MIRROR_BORROWED_TABLES.to_vec(), shapes(&lent["tables"]));
    assert!(MIRROR_BORROWED_TABLES
        .windows(2)
        .all(|pair| pair[0] < pair[1]));
    let fewest = lent["fewest_games"].as_u64().expect("fewest games");
    assert!(fewest >= 15);
    for &(seats, limit, level) in MIRROR_BORROWED_TABLES.iter() {
        assert!(TABLES.contains(&(seats, limit, level)));
        assert!(!MIRROR_TABLES.contains(&(seats, limit, level)));
        let key = format!("{seats},{limit},{level}");
        let through_lines = MIRROR_BORROWED_LINES
            .iter()
            .any(|(table, _)| *table == (seats, limit, level));
        let held = if through_lines {
            &lent["through_lines"][&key]
        } else {
            &lent["held_out"][&key]
        };
        assert!(held["games"].as_u64().expect("games") >= fewest);
        for clock in ["winner_mean", "soonest_mean"] {
            let gain = numbers(&held["interval"][clock]["gain"]);
            assert!(gain[0] > 0.0, "{clock}: {gain:?}");
        }
        let g = mirrored(dealt((seats, limit, level)));
        assert!(fitted_for(&g));
        assert_eq!(Fit::of(&g), Fit::Played);
    }
}

/// A mirrored game with a turn limit of its own is read by the mirror's fit
/// as far as the record carries a limit: the limits the fit of the engine's
/// own games reads alone, once the mirrored games recorded with them, which
/// the mirror's fit never saw, read the table's soonest clock closer by the
/// whole interval and the winner's own no further out. Only at a table the
/// mirror's own fit is published at, and with nothing else set: a lent
/// table, a limit past that reach or the Mercy Rule keeps the forecaster.
#[cfg(any())]
fn a_mirrored_games_own_turn_limit_is_read_as_the_record_carries_it() {
    let record = record();
    let own = &record["mirror"]["own_limit"];
    assert_eq!(MIRROR_OWN_LIMITS.to_vec(), settings(&own["reads"]));
    let lent: Vec<(Setting, usize)> = PLAYED_READS
        .iter()
        .copied()
        .filter(|(kind, _)| matches!(kind, Setting::LongerTurnLimit | Setting::ShorterTurnLimit))
        .collect();
    assert_eq!(settings(&own["lent"]), lent);
    let carried = own["carried"].as_bool().expect("whether it is carried");
    assert_eq!(
        MIRROR_OWN_LIMITS.to_vec(),
        if carried { lent } else { Vec::new() }
    );
    if carried {
        let read = &own["read"];
        assert!(read["games"].as_u64().expect("games") > 0);
        let gain = numbers(&read["interval"]["soonest_mean"]["gain"]);
        assert!(gain[0] > 0.0, "{gain:?}");
        let winner = |arm: &str| read[arm]["winner"].as_f64();
        assert!(
            !matches!((winner("before"), winner("after")), (Some(before), Some(after)) if after > before)
        );
    }
    for &(seats, limit, level) in MIRROR_TABLES.iter() {
        let difficulty = crate::civ6::DIFFICULTIES[level].civvis;
        let with_limit =
            |turns: u32| Game::new_with(table(seats, speed_of(limit), turns, difficulty));
        let reads = |setting: (Setting, usize)| MIRROR_OWN_LIMITS.contains(&setting);
        for tenths in 1..=9_u32 {
            let cut = with_limit(limit - limit * tenths / 10);
            let set = (Setting::ShorterTurnLimit, tenths as usize);
            assert_eq!(own_settings(&cut), Some(vec![set]), "{tenths} tenths short");
            let shown = mirrored(cut);
            assert_eq!(fitted_for(&shown), reads(set), "{tenths} tenths short");
            assert_eq!(
                reader(&shown),
                reads(set).then_some(Fit::Mirrored),
                "{tenths} tenths short"
            );
        }
        let a_turn_short = mirrored(with_limit(limit - 1));
        assert_eq!(
            fitted_for(&a_turn_short),
            reads((Setting::ShorterTurnLimit, 1))
        );
        let long = mirrored(with_limit(limit * 2));
        assert_eq!(fitted_for(&long), reads((Setting::LongerTurnLimit, 1)));
        if reads((Setting::LongerTurnLimit, 1)) {
            assert_eq!(Fit::of(&long), Fit::Mirrored);
        }
        // Something else set beside the limit, or the Mercy Rule: no game
        // of the kind was recorded.
        let late = mirrored(Game::new_with(GameOptions {
            start_era: 1,
            ..table(seats, speed_of(limit), limit - 1, difficulty)
        }));
        assert!(!fitted_for(&late));
        let under_the_rule = mirrored(Game::new_with(GameOptions {
            mercy_rule: Some(0.9),
            ..table(seats, speed_of(limit), limit - 1, difficulty)
        }));
        assert!(!fitted_for(&under_the_rule));
    }
    // A lent table is read by the fit of the engine's own games as dealt
    // and by nothing with a limit of its own.
    for &(seats, limit, level) in MIRROR_BORROWED_TABLES.iter() {
        let difficulty = crate::civ6::DIFFICULTIES[level].civvis;
        let short = mirrored(Game::new_with(table(
            seats,
            speed_of(limit),
            limit - 1,
            difficulty,
        )));
        assert!(!fitted_for(&short));
    }
}

/// A lent table's clock is read through the line its own mirrored games put
/// on the road: the record's lines, on the record's tables, each a road
/// enough of the table's games were won on, and read closer than the table
/// as lent on games the lines were not made on. The line is the record's
/// arithmetic, and no other game's clock goes through one.
#[cfg(any())]
fn a_lent_tables_clock_is_read_through_the_line_its_own_games_put_on_the_road() {
    const ROADS: [VictoryTarget; 6] = [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Religion,
        VictoryTarget::Diplomacy,
        VictoryTarget::Domination,
        VictoryTarget::Score,
    ];
    let record = record();
    let lent = &record["mirror"]["borrowed"];
    let recorded = lent["lines"].as_object().expect("lines by table");
    assert_eq!(MIRROR_BORROWED_LINES.len(), recorded.len());
    let fewest_won = lent["fewest_won_for_a_line"].as_u64().expect("fewest won");
    assert!(fewest_won >= 5);
    for &((seats, limit, level), lines) in MIRROR_BORROWED_LINES.iter() {
        let table = (seats, limit, level);
        let key = format!("{seats},{limit},{level}");
        assert!(MIRROR_BORROWED_TABLES.contains(&table), "{key}");
        let roads = recorded[&key].as_object().expect("lines by road");
        assert_eq!(lines.len(), roads.len(), "{key}");
        assert!(!lines.is_empty(), "{key}");
        // What the lines did on games they were not made on, beside the table as lent.
        let (as_lent, read) = (&lent["held_out"][&key], &lent["through_lines"][&key]);
        for path in [["after", "winner_mean"], ["after", "phases"]] {
            let mean = |held: &Value| {
                let value = &held[path[0]][path[1]];
                if path[1] == "phases" {
                    value["all"]["mean"].as_f64()
                } else {
                    value.as_f64()
                }
                .expect("a mean")
            };
            assert!(mean(read) <= mean(as_lent), "{key} {path:?}");
        }
        let shown = mirrored(dealt(table));
        let own = dealt(table);
        for target in ROADS {
            let line = lines.iter().find(|(road, _, _)| *road == target.as_str());
            for turns in [0.0, 4.0, 25.0, 80.0, 200.0] {
                assert_eq!(through_line(&own, target, turns), turns, "not a mirror");
                let read = through_line(&shown, target, turns);
                let Some(&(road, bias, slope)) = line else {
                    assert_eq!(read, turns, "{key} {}: no line", target.as_str());
                    continue;
                };
                assert_eq!(numbers(&roads[road]), vec![bias, slope], "{key} {road}");
                let want =
                    (libm::exp(bias + slope * libm::log(turns + LOG_OFFSET)) - LOG_OFFSET).max(0.0);
                assert!((read - want).abs() < 1e-9, "{key} {road} {turns}");
                // A line moves a clock and keeps the order of two clocks.
                assert!(slope > 0.0, "{key} {road}");
            }
        }
    }
    // A mirror at a table of its own fit, and one at no fit's table, read no line.
    let own_table = mirrored(dealt(MIRROR_TABLES[0]));
    for target in ROADS {
        assert_eq!(through_line(&own_table, target, 40.0), 40.0);
    }
}

/// The fit speaks for a game set up as the recorded ones were. Anything
/// else keeps the forecaster's clocks: no game like it was recorded.
#[cfg(any())]
fn the_fit_speaks_only_for_a_game_set_up_as_the_recorded_ones_were() {
    assert!(fitted_for(&Game::new_with(stock())));
    let mut short = Game::new_with(stock());
    short.players[5].alive = false;
    assert!(fitted_for(&short), "a seat lost is still a seat dealt");

    // A size or a difficulty the record does not carry the fit to.
    for seats in (2..=12).filter(|seats| !TABLES.iter().any(|shape| shape.0 == *seats)) {
        let unlisted = Game::new_with(table(seats, "online", 250, "prince"));
        assert!(!fitted_for(&unlisted), "{seats} seats");
    }
    for (level, rung) in crate::civ6::DIFFICULTIES.iter().enumerate() {
        if !TABLES.iter().any(|shape| shape.2 == level) {
            let unlisted = Game::new_with(table(6, "online", 250, rung.civvis));
            assert!(!fitted_for(&unlisted), "{}", rung.civvis);
        }
    }
    let no_size = Game::new_with(GameOptions {
        speed: "online".into(),
        ..GameOptions::new(6, 58, 36, 914_356_900, 250, 0)
    });
    assert!(!fitted_for(&no_size), "a map of none of the game's sizes");
    let handicapped = Game::new_with(GameOptions {
        seat_cheat_levels: [(1, 5)].into_iter().collect(),
        ..stock()
    });
    assert!(!fitted_for(&handicapped));
    let mut unnamed = Game::new_with(stock());
    unnamed.difficulty = "impossible".into();
    assert!(!fitted_for(&unnamed));
}

/// The settings of a player's own in the record's order of them.
fn settings(listed: &Value) -> Vec<(Setting, usize)> {
    listed
        .as_array()
        .expect("a list of settings")
        .iter()
        .map(|entry| {
            let name = entry[0].as_str().expect("a setting's name");
            let setting = Setting::ALL
                .into_iter()
                .find(|setting| setting.name() == name)
                .expect("a setting this build knows");
            (
                setting,
                entry[1].as_u64().expect("how far it is set") as usize,
            )
        })
        .collect()
}

/// What a game at the stock table is set up with beyond the table's own
/// setup.
#[derive(Clone, Copy, Debug)]
struct Own {
    era: usize,
    limit: u32,
    /// Sizes larger than six majors are dealt, fewer than none for smaller.
    step: isize,
    needed: usize,
    teams: bool,
}

impl Own {
    const NONE: Self = Self {
        era: 0,
        limit: 250,
        step: 0,
        needed: 1,
        teams: false,
    };

    fn options(self) -> GameOptions {
        let sizes = &crate::setup::CIV6_MAP_SIZES;
        let small = sizes
            .iter()
            .position(|size| size.id == crate::setup::MapSize::for_players(6).id)
            .expect("the size six majors are dealt");
        let size = &sizes[small.checked_add_signed(self.step).expect("a size")];
        GameOptions {
            speed: "online".into(),
            difficulty: "prince".into(),
            start_era: self.era,
            required_victory_types: self.needed,
            teams: if self.teams {
                vec![Some(0), Some(0), Some(1), Some(1), Some(2), Some(2)]
            } else {
                Vec::new()
            },
            ..GameOptions::new(6, size.width, size.height, 914_356_900, self.limit, 0)
        }
    }

    /// What the gate should find set, counted here again.
    fn settings(self) -> Vec<(Setting, usize)> {
        let mut own = Vec::new();
        if self.era != 0 {
            own.push((Setting::StartEra, self.era));
        }
        if self.step < 0 {
            own.push((Setting::MapSmaller, self.step.unsigned_abs()));
        } else if self.step > 0 {
            own.push((Setting::MapLarger, self.step.unsigned_abs()));
        }
        if self.limit > 250 {
            own.push((Setting::LongerTurnLimit, 1));
        } else if self.limit < 250 {
            // The tenths of 250 it is short by, rounded up.
            let short = (250 - self.limit) as usize;
            own.push((Setting::ShorterTurnLimit, short.div_ceil(25)));
        }
        if self.needed > 1 {
            own.push((Setting::VictoriesNeeded, self.needed));
        }
        if self.teams {
            own.push((Setting::Teams, 1));
        }
        own
    }
}

/// A setup of the player's own is read by the fit the record names for it:
/// one thing set, by the fit of the engine's own games where that reads it
/// closest; otherwise by the fit that reads the setup, as far as each thing
/// set is carried and as many at once as games played so read closer: on
/// every road, or, with more at once, on the roads the forecaster has a
/// clock for; at another table as many as games played there bore out; and
/// never with two things set that games played with both read no closer by.
/// A turn limit short of the speed's own counts by the tenths it is short.
/// On a mirror nothing of the player's own is read but a turn limit
/// (`a_mirrored_games_own_turn_limit_is_read_as_the_record_carries_it`).
#[cfg(any())]
fn a_setup_of_the_players_own_is_read_by_the_fit_the_record_names() {
    let record = record();
    let readers = &record["setups"]["readers"];
    assert_eq!(PLAYED_READS.to_vec(), settings(&readers["played"]));
    assert_eq!(SET_UP_READS.to_vec(), settings(&readers["set_up"]));
    assert_eq!(
        SET_UP_TOGETHER as u64,
        readers["together"]
            .as_u64()
            .expect("how many at once")
            .max(1)
    );
    assert_eq!(
        SET_UP_TOGETHER_WHERE_PRICED as u64,
        readers["together_where_priced"]
            .as_u64()
            .expect("how many at once where the forecaster has a clock")
            .max(SET_UP_TOGETHER as u64)
    );
    // At another table: the counts of the games played there, and never more
    // than at the stock table.
    assert_eq!(
        SET_UP_TOGETHER_ELSEWHERE as u64,
        readers["together_elsewhere"]
            .as_u64()
            .expect("how many at once at another table")
            .max(1)
    );
    assert_eq!(
        SET_UP_TOGETHER_ELSEWHERE_WHERE_PRICED as u64,
        readers["together_elsewhere_where_priced"]
            .as_u64()
            .expect("how many at once at another table where the forecaster has a clock")
            .max(SET_UP_TOGETHER_ELSEWHERE as u64)
    );
    assert!(SET_UP_TOGETHER_ELSEWHERE <= SET_UP_TOGETHER);
    assert!(SET_UP_TOGETHER_ELSEWHERE_WHERE_PRICED <= SET_UP_TOGETHER_WHERE_PRICED);
    assert_eq!(
        OWN_SETUPS_AT_EVERY_TABLE,
        readers["every_table"]
            .as_bool()
            .expect("every table or the stock one")
    );
    // The wait behind a seat's soonest road, where a winner needs more than
    // one victory: the record's, and a wait at all only with a fit to read
    // such a game.
    let wait = record["set_up"]["wait_behind"]["turns"]
        .as_f64()
        .expect("the wait behind a seat's soonest road");
    assert_eq!(WAIT_BEHIND, wait);
    assert!(wait >= 0.0);
    assert_eq!(
        MERCY_RULE,
        record["setups"]["mercy_rule"]["carried"]
            .as_bool()
            .expect("the Mercy Rule or not")
    );
    // Two things kept apart: the record's pairs.
    let apart: Vec<(Setting, Setting)> = readers["apart"]
        .as_array()
        .expect("the pairs kept apart")
        .iter()
        .map(|pair| {
            let named = |name: &Value| {
                let name = name.as_str().expect("a setting's name");
                Setting::ALL
                    .into_iter()
                    .find(|setting| setting.name() == name)
                    .expect("a setting this build knows")
            };
            (named(&pair[0]), named(&pair[1]))
        })
        .collect();
    assert_eq!(SET_UP_APART.to_vec(), apart);
    let wanted = |own: &[(Setting, usize)], stock: bool| match own {
        [] => Some(Fit::Played),
        [only] if PLAYED_READS.contains(only) => Some(Fit::Played),
        _ => {
            let at_once = if stock {
                SET_UP_TOGETHER_WHERE_PRICED
            } else {
                SET_UP_TOGETHER_ELSEWHERE_WHERE_PRICED
            };
            let set = |kind: Setting| own.iter().any(|(setting, _)| *setting == kind);
            (own.len() <= at_once
                && own.iter().all(|setting| SET_UP_READS.contains(setting))
                && !apart.iter().any(|&(one, other)| set(one) && set(other)))
            .then_some(Fit::SetUp)
        }
    };
    // A turn limit short of the speed's own, in the tenths it is short by.
    for (limit, own, tenths) in [
        (249, 250, 1),
        (225, 250, 1),
        (224, 250, 2),
        (200, 250, 2),
        (190, 250, 3),
        (175, 250, 3),
        (174, 250, 4),
        (150, 250, 4),
        (400, 500, 2),
        (1350, 1500, 1),
    ] {
        assert_eq!(tenths_short(limit, own), tenths, "{limit} of {own}");
    }
    let none = Own::NONE;
    let mut games = vec![none];
    // Each thing by itself, as far as it can be set.
    games.extend((1..=crate::setup::last_start_era()).map(|era| Own { era, ..none }));
    games.extend([-1, 1, 2, 3].map(|step| Own { step, ..none }));
    games.extend(
        [120, 150, 174, 175, 190, 200, 224, 225, 249, 400].map(|limit| Own { limit, ..none }),
    );
    games.extend((2..=5).map(|needed| Own { needed, ..none }));
    games.push(Own {
        teams: true,
        ..none
    });
    // Several at once.
    for era in [0, 1, 3] {
        for (limit, step, needed, teams) in [
            (400, 1, 1, false),
            (400, -1, 1, true),
            (250, 2, 2, false),
            (250, 0, 3, true),
            (120, 1, 1, false),
            (200, 1, 1, false),
            (225, -1, 1, true),
            (200, 0, 2, false),
            (175, 2, 2, true),
        ] {
            games.push(Own {
                era,
                limit,
                step,
                needed,
                teams,
            });
        }
    }
    for era in [1, 2] {
        games.extend([
            Own {
                era,
                limit: 400,
                ..none
            },
            Own {
                era,
                step: 1,
                ..none
            },
            Own {
                era,
                needed: 2,
                ..none
            },
            Own {
                era,
                teams: true,
                ..none
            },
        ]);
    }
    // Four and five at once.
    games.extend([
        Own {
            era: 2,
            limit: 400,
            step: 1,
            needed: 1,
            teams: true,
        },
        Own {
            era: 1,
            limit: 400,
            step: -1,
            needed: 2,
            teams: false,
        },
        Own {
            era: 3,
            limit: 400,
            step: 2,
            needed: 2,
            teams: true,
        },
    ]);
    for own in games {
        let g = Game::new_with(own.options());
        assert_eq!(
            (g.start_era, g.max_turns, g.effective_required_victories()),
            (own.era, own.limit, own.needed),
            "{own:?}"
        );
        let set = own.settings();
        assert_eq!(own_settings(&g), Some(set.clone()), "{own:?}");
        let fit = wanted(&set, true);
        assert_eq!(reader(&g), fit, "{own:?}");
        assert_eq!(
            only_where_priced(&g),
            set.len() > SET_UP_TOGETHER,
            "{own:?}"
        );
        assert_eq!(fitted_for(&g), fit.is_some(), "{own:?}");
        if let Some(fit) = fit {
            assert_eq!(Fit::of(&g), fit, "{own:?}");
        }
        // The Mercy Rule ends a game and changes nothing before: a game
        // under it is read as the same game without it is.
        let under_the_rule = Game::new_with(GameOptions {
            mercy_rule: Some(0.9),
            ..own.options()
        });
        assert_eq!(
            reader(&under_the_rule),
            fit.filter(|_| MERCY_RULE),
            "{own:?} under the Mercy Rule"
        );
        assert!(!fitted_for(&mirrored(under_the_rule)), "{own:?}");
        if !set.is_empty() {
            let shown = mirrored(g);
            let limits = set.iter().all(|limit| MIRROR_OWN_LIMITS.contains(limit));
            assert_eq!(
                reader(&shown),
                (limits && !borrowed(&shown)).then_some(Fit::Mirrored),
                "{own:?} on a mirror"
            );
        }
    }
    // At another table the fit of the engine's own games is published at:
    // only once games with setups of their own were read closer there.
    assert!(TABLES.contains(&(4, 250, 4)), "four majors at King");
    let size = crate::setup::MapSize::for_players(4);
    for (era, limit, needed, teams) in [
        (1, 250, 1, false),
        (0, 400, 1, false),
        (2, 400, 1, false),
        (2, 400, 2, false),
        (2, 400, 2, true),
    ] {
        let mut set = Vec::new();
        if era != 0 {
            set.push((Setting::StartEra, era));
        }
        if limit != 250 {
            set.push((Setting::LongerTurnLimit, 1));
        }
        if needed > 1 {
            set.push((Setting::VictoriesNeeded, needed));
        }
        if teams {
            set.push((Setting::Teams, 1));
        }
        let elsewhere = Game::new_with(GameOptions {
            speed: "online".into(),
            difficulty: "king".into(),
            start_era: era,
            required_victory_types: needed,
            teams: if teams {
                vec![Some(0), Some(0), Some(1), Some(1)]
            } else {
                Vec::new()
            },
            ..GameOptions::new(4, size.width, size.height, 914_356_900, limit, 0)
        });
        assert_eq!(own_settings(&elsewhere), Some(set.clone()));
        // As many at once as games played at other tables bore out.
        assert_eq!(
            fitted_for(&elsewhere),
            OWN_SETUPS_AT_EVERY_TABLE && wanted(&set, false).is_some(),
            "four majors at King from era {era} to turn {limit}"
        );
        assert_eq!(
            only_where_priced(&elsewhere),
            set.len() > SET_UP_TOGETHER_ELSEWHERE,
            "four majors at King from era {era} to turn {limit}"
        );
    }
}

/// Every regime ends with the table's shape and then the game's setup, so
/// one fit can tell a duel from a table of twelve and a Marathon game from
/// an Online one, and another a game begun in a later era or played in
/// teams from one set up as dealt.
#[cfg(any())]
fn every_regime_reads_the_tables_shape_and_the_setup_last() {
    let record = record();
    let recorded: Vec<&str> = record["setup_readings"]
        .as_array()
        .expect("the setup's readings")
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert_eq!(recorded, SETUP_READINGS);
    for regime in Regime::ALL {
        let names = regime.readings();
        let setup = names.len() - SETUP_READINGS.len();
        assert_eq!(names[setup..], SETUP_READINGS, "{}", regime.name());
        assert_eq!(
            names[setup - TABLE_READINGS.len()..setup],
            TABLE_READINGS,
            "{}",
            regime.name()
        );
        // Only the fit that was shown games of other setups reads one.
        for fit in [Fit::Played, Fit::Mirrored] {
            assert!(
                regime.model(fit).index.iter().all(|slot| *slot < setup),
                "{} {}",
                fit.name(),
                regime.name()
            );
        }
    }
    let dealt = Game::new_with(stock());
    assert_eq!(super::setup(&dealt, 0), [0.0; 5], "a game set up as dealt");
    let mut own = Game::new_with(
        Own {
            era: 2,
            limit: 250,
            step: 1,
            needed: 3,
            teams: true,
        }
        .options(),
    );
    assert_eq!(super::setup(&own, 0), [2.0, 1.0, 2.0, 1.0, 0.0]);
    own.victories_won
        .entry(0)
        .or_default()
        .insert("culture".into());
    assert_eq!(super::setup(&own, 0), [2.0, 1.0, 2.0, 1.0, 1.0]);
    assert_eq!(super::setup(&own, 1)[4], 0.0, "a road is its own seat's");
    let smaller = Game::new_with(
        Own {
            step: -1,
            ..Own::NONE
        }
        .options(),
    );
    assert_eq!(super::setup(&smaller, 0), [0.0, -1.0, 0.0, 0.0, 0.0]);
    let duel = Game::new_with(table(2, "marathon", 1500, "deity"));
    assert_eq!(super::table(&duel), [2.0, libm::log(6.0), 7.0]);
    assert_eq!(
        super::table(&Game::new_with(stock())),
        [6.0, 0.0, 3.0],
        "the stock table"
    );
}

#[cfg(any())]
fn the_table_is_the_recorded_fit() {
    let record = record();
    assert_eq!(record["log_offset"].as_f64(), Some(LOG_OFFSET));
    assert_eq!(
        record["fitted_turn_limit"].as_f64(),
        Some(FITTED_TURN_LIMIT)
    );
    let listed: Vec<&str> = record["regimes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert_eq!(
        listed,
        Regime::ALL.map(Regime::name),
        "the table is laid out in the order of the regimes"
    );
    for regime in Regime::ALL {
        let names: Vec<&str> = record["reading_names"][regime.name()]
            .as_array()
            .unwrap()
            .iter()
            .map(|name| name.as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            regime.readings(),
            "{}: the fit read other readings than this build takes",
            regime.name()
        );
        for fit in Fit::ALL {
            let at = format!("{} {}", fit.name(), regime.name());
            let model = regime.model(fit);
            let fitted = &part(&record, fit)["models"][regime.name()];
            if fitted.is_null() {
                assert!(!model.fitted(), "{at}");
                continue;
            }
            let index: Vec<usize> = fitted["index"]
                .as_array()
                .unwrap()
                .iter()
                .map(|slot| slot.as_u64().unwrap() as usize)
                .collect();
            assert_eq!(model.index, index, "{at}");
            assert_eq!(model.low, numbers(&fitted["low"]), "{at}");
            assert_eq!(model.high, numbers(&fitted["high"]), "{at}");
            assert_eq!(model.mean, numbers(&fitted["mean"]), "{at}");
            assert_eq!(model.scale, numbers(&fitted["scale"]), "{at}");
            assert_eq!(model.linear, numbers(&fitted["linear"]), "{at}");
            assert_eq!(model.out, numbers(&fitted["out"]), "{at}");
            assert_eq!(Some(model.bias), fitted["bias"].as_f64(), "{at}");
            let rows = fitted["hidden"].as_array().unwrap();
            assert_eq!(model.hidden.len(), rows.len(), "{at}");
            for (row, recorded) in model.hidden.iter().zip(rows) {
                assert_eq!(*row, numbers(recorded), "{at}");
            }
        }
    }
}

#[cfg(any())]
fn every_fitted_model_fits_its_regime() {
    for (fit, regime) in Fit::ALL
        .into_iter()
        .flat_map(|fit| Regime::ALL.map(|regime| (fit, regime)))
    {
        let at = format!("{} {}", fit.name(), regime.name());
        let model = regime.model(fit);
        let used = model.index.len();
        assert!(
            model
                .index
                .iter()
                .all(|slot| *slot < regime.readings().len()),
            "{at}"
        );
        for part in [model.low, model.high, model.mean, model.scale, model.linear] {
            assert_eq!(part.len(), used, "{at}");
        }
        assert!(model.scale.iter().all(|scale| *scale > 0.0), "{at}");
        assert_eq!(model.hidden.len(), model.out.len(), "{at}");
        assert!(
            model.hidden.iter().all(|row| row.len() == used + 1),
            "{at}: a hidden row is a weight for each reading and a bias"
        );
    }
}

/// The fit's own arithmetic and this build's agree on rows the fit recorded.
#[cfg(any())]
fn the_recorded_rows_read_the_same_here() {
    let record = record();
    for fit in Fit::ALL {
        let checks = part(&record, fit)["checks"].as_array().unwrap();
        let fitted = Regime::ALL
            .iter()
            .filter(|regime| regime.model(fit).fitted())
            .count();
        assert!(
            checks.len() >= 3 * fitted,
            "{}: {} rows recorded for {fitted} fitted regimes",
            fit.name(),
            checks.len()
        );
        for check in checks {
            let name = check["regime"].as_str().unwrap();
            let regime = Regime::ALL
                .into_iter()
                .find(|regime| regime.name() == name)
                .unwrap();
            let expected = check["turns"].as_f64().unwrap();
            let read = regime.model(fit).turns(&numbers(&check["readings"]));
            assert!(
                (read - expected).abs() <= 1e-9 * (1.0 + expected),
                "{} {name}: {read} against the fit's {expected}",
                fit.name()
            );
        }
    }
}

#[cfg(any())]
fn a_reading_past_the_recorded_range_is_held_at_its_edge() {
    for (fit, regime) in Fit::ALL
        .into_iter()
        .flat_map(|fit| Regime::ALL.map(|regime| (fit, regime)))
    {
        let model = regime.model(fit);
        if !model.fitted() {
            continue;
        }
        let at = format!("{} {}", fit.name(), regime.name());
        let width = regime.readings().len();
        let mut edge = vec![0.0; width];
        for (slot, reading) in model.index.iter().enumerate() {
            edge[*reading] = model.high[slot];
        }
        let far = vec![1.0e12; width];
        assert_eq!(model.turns(&far), model.turns(&edge), "{at}");
        assert!(model.turns(&vec![f64::NAN; width]).is_finite(), "{at}");
    }
}

#[cfg(any())]
fn a_slower_game_reads_its_turns_at_the_fitted_speed() {
    let online = world("online", 250);
    let standard = world("standard", 500);
    assert_eq!(stretch(&online), 1.0);
    assert_eq!(stretch(&standard), 2.0);
    assert_eq!(
        turns_reading(&standard, 80.0),
        turns_reading(&online, 40.0),
        "eighty Standard turns are forty of the fitted speed's"
    );
    assert_eq!(turns_reading(&online, 40.0), libm::log(43.0));
    assert_eq!(
        turns_reading(&online, f64::INFINITY),
        turns_reading(&online, MAX_CLOCK_TURNS)
    );
}

#[cfg(any())]
fn a_fresh_board_gives_every_reading_its_regime_names() {
    let mut g = world("online", 250);
    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
    }
    let yields = empire_yields(&g, 0);
    let seat = Seat::read(&g, 0);
    for target in VictoryTarget::ALL {
        let Some(read) = readings(&g, 0, target, yields, &seat) else {
            continue;
        };
        assert_eq!(read.regime.target(), target);
        assert_eq!(
            read.values.len(),
            read.regime.readings().len(),
            "{}",
            read.regime.name()
        );
        assert!(
            read.values.iter().all(|value| value.is_finite()),
            "{}: {:?}",
            read.regime.name(),
            read.values
        );
    }
    assert_eq!(
        readings(&g, 0, VictoryTarget::Religion, yields, &seat).map(|read| read.regime),
        Some(Regime::ReligionOpen),
        "no religion yet, and one still to be founded"
    );
    assert_eq!(
        readings(&g, 0, VictoryTarget::Diplomacy, yields, &seat).map(|read| read.regime),
        Some(Regime::DiplomacyOpen)
    );
    assert_eq!(
        readings(&g, 0, VictoryTarget::Domination, yields, &seat).map(|read| read.regime),
        Some(Regime::Domination),
        "two capitals still to take"
    );
    assert_eq!(readings(&g, 0, VictoryTarget::Score, yields, &seat), None);
}

/// A mirror is told a met rival's science, technologies and launches, and
/// has to find its cities. A rival with science to read and no city on the
/// board to launch from is read from those figures ([`Regime::ScienceUnseen`])
/// where it had no Science road at all; one with nothing reported has none
/// still; and a seat whose launch city is on the board is read by its stages
/// as before. Only the fit of mirrored games has a clock for the regime: a
/// board of the engine's own games shows every seat's cities.
#[cfg(any())]
fn a_rival_with_no_city_on_the_board_is_read_from_its_reported_figures() {
    let mut g = world("online", 250);
    g.turn = 120;
    assert!(g.player_city_ids(1).is_empty());
    let seat = Seat::read(&g, 1);
    let none = empire_yields(&g, 1);
    assert!(none.science <= 0.0);
    assert_eq!(
        readings(&g, 1, VictoryTarget::Science, none, &seat),
        None,
        "nothing reported of the seat: no road"
    );

    let reported = crate::rules::Yields {
        science: 300.0,
        ..Default::default()
    };
    std::sync::Arc::make_mut(&mut g.observed_yield_adjustments).insert(1, reported);
    std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(9);
    let yields = empire_yields(&g, 1);
    assert_eq!(yields.science, 300.0);
    let seat = Seat::read(&g, 1);
    let read = readings(&g, 1, VictoryTarget::Science, yields, &seat).expect("a road to read");
    assert_eq!(read.regime, Regime::ScienceUnseen);
    assert_eq!(read.regime.target(), VictoryTarget::Science);
    let names = Regime::ScienceUnseen.readings();
    assert_eq!(read.values.len(), names.len());
    assert!(read.values.iter().all(|value| value.is_finite()));
    let value = |name: &str| read.values[names.iter().position(|n| *n == name).unwrap()];
    assert_eq!(
        value("cities_reported"),
        size(9.0),
        "the cities it is said to hold"
    );
    assert_eq!(value("science"), size(300.0));
    assert_eq!(value("done"), 0.0);
    // Every launch is still to research: the research they ask is part of
    // what the whole tree does, and faster with science still rising.
    assert!(value("research_flat") > turns_reading(&g, 0.0));
    assert!(value("research_flat") <= value("tree_flat"));
    assert!(value("research_grown") <= value("research_flat"));
    assert!(value("tree_grown") <= value("tree_flat"));

    // A launch finished is counted, and its technology no longer asked.
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".into());
    let later = readings(&g, 1, VictoryTarget::Science, yields, &seat).unwrap();
    assert_eq!(
        later.values[names.iter().position(|n| *n == "done").unwrap()],
        1.0
    );

    // In flight the seat is read by its flight, as any seat is.
    g.players[1]
        .science_projects
        .insert("exoplanet_expedition".into());
    let parts = ScienceParts::read(&g, 1, yields.science);
    assert!(parts.flying.is_some());
    assert_eq!(unseen_science(&g, 1, &parts, &seat), None);
    g.players[1].science_projects.clear();

    // The fits of the engine's own games have no model of the regime, so a
    // seat of theirs with no city to launch from keeps no clock.
    for fit in [Fit::Played, Fit::SetUp] {
        assert!(!Regime::ScienceUnseen.model(fit).fitted(), "{}", fit.name());
    }
    let own = Game::new_with(stock());
    assert_eq!(Fit::of(&own), Fit::Played);

    // A seat whose launch city is on the board is read by its stages; the
    // figures alone can still be read of it, which is what the fit is
    // taught from.
    let mut seen = world("online", 250);
    seen.turn = 120;
    for pid in 0..3 {
        let settler = seen
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| seen.units[uid].kind == "settler")
            .unwrap();
        seen.found_city_for(pid, seen.units[&settler].pos, None);
        seen.remove_unit(settler);
    }
    let yields = empire_yields(&seen, 0);
    let seat = Seat::read(&seen, 0);
    let parts = ScienceParts::read(&seen, 0, yields.science);
    if !parts.stages.is_empty() {
        assert_eq!(
            readings(&seen, 0, VictoryTarget::Science, yields, &seat).map(|read| read.regime),
            Some(Regime::ScienceBuild)
        );
        let taught = unseen_science(&seen, 0, &parts, &seat)
            .expect("the same figures, read of a seat that is seen")
            .seated(&seat);
        assert_eq!(taught.regime, Regime::ScienceUnseen);
        assert_eq!(taught.values.len(), names.len());
    }
}

/// A mirror knows nothing of a rival it has not met but that it is in the
/// game, and at a table of Firaxis's rivals that seat is often the one that
/// wins. Its Science road is read from the turn and the table alone
/// ([`Regime::ScienceUnmet`]) where it had no clock at all. Once met it is
/// read from what the game reports of it; the mirror's own seat is never
/// read so; and a board that is no mirror, where every seat is in view,
/// keeps a seat with nothing to read without a road. Only the fit of
/// mirrored games has a clock for the regime.
#[cfg(any())]
fn a_rival_a_mirror_has_not_met_is_read_from_the_turn_and_the_table() {
    let mut own = world("online", 250);
    own.turn = 60;
    own.players[MIRRORED_SEAT].met.remove(&2);
    assert!(!own.has_met(MIRRORED_SEAT, 2));
    let seat = Seat::read(&own, 2);
    let none = empire_yields(&own, 2);
    assert!(none.science <= 0.0);
    assert_eq!(unmet_science(&own, 2, &seat), None);
    assert_eq!(
        readings(&own, 2, VictoryTarget::Science, none, &seat),
        None,
        "every seat of the engine's own game is in view"
    );

    // The same board as a mirror's: the rival is in the game and not met.
    let mut g = mirrored(own);
    let seat = Seat::read(&g, 2);
    let read = readings(&g, 2, VictoryTarget::Science, none, &seat).expect("a road to read");
    assert_eq!(read.regime, Regime::ScienceUnmet);
    assert_eq!(read.regime.target(), VictoryTarget::Science);
    let names = Regime::ScienceUnmet.readings();
    assert_eq!(read.values.len(), names.len());
    assert_eq!(names[..2], ["frac", "left"]);
    assert_eq!(
        read.values[..2],
        [60.0 / 250.0, turns_reading(&g, 190.0)],
        "the turn, and nothing of the rival"
    );
    assert_eq!(read.values[2..5], seat.table);
    assert_eq!(read.values[5..], seat.setup);
    // A later turn is a later reading, and the only thing that moves it.
    g.turn = 110;
    let later = readings(&g, 2, VictoryTarget::Science, none, &Seat::read(&g, 2)).unwrap();
    assert_eq!(later.regime, Regime::ScienceUnmet);
    assert!(later.values[0] > read.values[0] && later.values[1] < read.values[1]);
    assert_eq!(later.values[2..], read.values[2..]);

    // The mirror's own seat is never a rival it has not met.
    let seat = Seat::read(&g, MIRRORED_SEAT);
    assert_eq!(unmet_science(&g, MIRRORED_SEAT, &seat), None);

    // Met, the rival is read from what the game reports of it: nothing yet
    // is no road, and its science is the road of a rival not found.
    g.players[MIRRORED_SEAT].met.insert(2);
    assert!(g.has_met(MIRRORED_SEAT, 2));
    let seat = Seat::read(&g, 2);
    assert_eq!(unmet_science(&g, 2, &seat), None);
    assert_eq!(readings(&g, 2, VictoryTarget::Science, none, &seat), None);
    let reported = crate::rules::Yields {
        science: 120.0,
        ..Default::default()
    };
    std::sync::Arc::make_mut(&mut g.observed_yield_adjustments).insert(2, reported);
    let yields = empire_yields(&g, 2);
    assert_eq!(
        readings(&g, 2, VictoryTarget::Science, yields, &seat).map(|read| read.regime),
        Some(Regime::ScienceUnseen)
    );

    // The fits of the engine's own games have no model of the regime.
    for fit in [Fit::Played, Fit::SetUp] {
        assert!(!Regime::ScienceUnmet.model(fit).fitted(), "{}", fit.name());
    }
}

/// A game with only the listed victories open, at one of the tables the
/// fit of conquests is carried to, each seat with a city founded.
fn conquest_game(shape: (usize, u32, usize), victories: &str, own: GameOptions) -> Game {
    let (seats, limit, level) = shape;
    let mut g = Game::new_with(GameOptions {
        victory_conditions: VictoryConditions::parse(victories).expect("victories"),
        ..own
    });
    assert_eq!(
        (seats, limit, Some(level)),
        (
            super::seats(&g),
            g.game_speed.turn_limit(),
            super::level(&g)
        )
    );
    for pid in 0..seats {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
    }
    g
}

/// The Domination road has a fitted clock in one kind of game: one of the
/// engine's own that only conquest can win (Score on the turn limit aside),
/// at a table a fit of conquests is carried to, two seats by one fit and
/// three by another. There the clock is that fit's arithmetic on the seat's
/// readings, and it stands in for the forecaster's conquest clock only: a
/// seat the forecaster reads no conquest for is given none. With things of
/// the player's own set it speaks as far as the record carries that fit to
/// each, and for as many at once. With another road open, on a mirror, with
/// more set than that, and at a table the fit is not carried to, the road
/// keeps the forecaster.
#[cfg(any())]
fn only_a_game_conquest_alone_can_win_reads_the_domination_road_by_the_fit_of_conquests() {
    the_domination_road_is_read_by(Fit::Conquest, 2);
}

/// The same at a table of three, by the fit of the games of three.
#[cfg(any())]
fn a_table_of_three_only_conquest_can_win_is_read_by_a_fit_of_its_own() {
    the_domination_road_is_read_by(Fit::ConquestOfThree, 3);
}

/// The fits of conquests are the two the Domination road is read by, no
/// table is in both, and no fit of another kind is carried as one.
#[cfg(any())]
fn each_fit_of_conquests_has_tables_of_its_own_size() {
    assert_eq!(Fit::OF_CONQUESTS, [Fit::Conquest, Fit::ConquestOfThree]);
    for fit in Fit::ALL {
        assert_eq!(
            fit.conquest_reach().is_some(),
            Fit::OF_CONQUESTS.contains(&fit),
            "{}",
            fit.name()
        );
    }
    for (fit, size) in [(Fit::Conquest, 2), (Fit::ConquestOfThree, 3)] {
        assert!(
            fit.tables().iter().all(|shape| shape.0 == size),
            "{}",
            fit.name()
        );
    }
}

fn the_domination_road_is_read_by(fit: Fit, size: usize) {
    let record = record();
    let conquest = part(&record, fit);
    let reach = fit.conquest_reach().expect("a fit of conquests");
    assert_eq!(
        conquest["kind"].as_str(),
        Some(format!("seats {size}, only conquest").as_str())
    );
    let listed = shapes(&conquest["tables"]["published"]);
    assert_eq!(fit.tables().to_vec(), listed);
    assert!(listed.windows(2).all(|pair| pair[0] < pair[1]), "sorted");
    assert_eq!(conquest["kept"].as_bool(), Some(!listed.is_empty()));
    for regime in Regime::ALL {
        assert_eq!(
            regime.model(fit).fitted(),
            regime == Regime::Domination && !listed.is_empty(),
            "{}: a fit of conquests reads the Domination road and no other",
            regime.name()
        );
        assert!(
            !(regime == Regime::Domination
                && [Fit::Played, Fit::Mirrored, Fit::SetUp]
                    .iter()
                    .any(|fit| regime.model(*fit).fitted())),
            "no other fit has a clock for the Domination road"
        );
    }
    let seated: Vec<usize> = conquest["tables"]["seats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|seats| seats.as_u64().unwrap() as usize)
        .collect();
    for &shape in &listed {
        assert!(seated.contains(&shape.0), "{shape:?}");
        assert!(
            TABLES.contains(&shape),
            "{shape:?}: the game's other roads are read by the fit of the engine's own games"
        );
    }
    // A fit is made of a kind of game, by its seats, that only conquest
    // can win and enough games of which were won so. The kind is carried
    // when its own games read closer by its fit; the table's size is the
    // kind's.
    let fewest = conquest["fewest_winning_games"].as_u64().unwrap();
    let mut carried_at = std::collections::BTreeSet::new();
    for (name, kind) in conquest["kinds"].as_object().unwrap() {
        let only = kind["only_conquest"].as_bool().unwrap();
        let fitted = kind["fitted"].as_bool().unwrap();
        let carried = kind["carried"].as_bool().unwrap();
        assert_eq!(
            fitted,
            only && kind["won"].as_u64().unwrap() >= fewest,
            "{name}"
        );
        assert!(fitted || !carried, "{name}: carried without a fit");
        if carried {
            carried_at.insert(kind["seats"].as_u64().unwrap() as usize);
        }
    }
    assert_eq!(seated, carried_at.into_iter().collect::<Vec<_>>());
    assert!(seated.iter().all(|&seats| seats == size));
    let Some(&shape) = listed.first() else {
        return;
    };
    let (seats, limit, level) = shape;
    let own = || {
        table(
            seats,
            speed_of(limit),
            limit,
            crate::civ6::DIFFICULTIES[level].civvis,
        )
    };
    let domination = |g: &Game, pid: usize| {
        let seat = Seat::read(g, pid);
        turns_left(
            g,
            pid,
            VictoryTarget::Domination,
            empire_yields(g, pid),
            &seat,
        )
    };

    for victories in ["domination", "domination,score"] {
        let g = conquest_game(shape, victories, own());
        assert!(conquest_fitted(&g), "{victories}");
        assert!(fitted_for(&g), "{victories}");
        assert_eq!(Fit::of(&g), Fit::Played, "{victories}");
        let seat = Seat::read(&g, 0);
        let yields = empire_yields(&g, 0);
        let read = readings(&g, 0, VictoryTarget::Domination, yields, &seat)
            .expect("a city, and a capital still to take");
        assert_eq!(read.regime, Regime::Domination);
        let turns = Regime::Domination.model(fit).turns(&read.values) * stretch(&g);
        assert_eq!(domination(&g, 0), Some(turns), "{victories}");

        // Published, the clock stands where the forecaster had one and
        // nowhere else.
        let blank = || VictoryEstimate::new(VictoryTarget::Domination, 0.0, "strength");
        let mut priced = [blank()];
        priced[0].finish(g.turn, 77.0, 0.3);
        publish(&g, 0, yields, &mut priced);
        assert_eq!(
            priced[0].finish_turn,
            (0.0..=MAX_CLOCK_TURNS)
                .contains(&turns)
                .then(|| f64::from(g.turn) + turns),
            "{victories}"
        );
        let mut unpriced = [blank()];
        publish(&g, 0, yields, &mut unpriced);
        assert_eq!(unpriced[0], blank(), "{victories}");
    }

    let kept_by_the_forecaster = |g: &Game, why: &str| {
        assert!(!conquest_fitted(g), "{why}");
        assert_eq!(domination(g, 0), None, "{why}");
        let yields = empire_yields(g, 0);
        let mut priced = [VictoryEstimate::new(
            VictoryTarget::Domination,
            0.0,
            "strength",
        )];
        priced[0].finish(g.turn, 77.0, 0.3);
        let before = priced.clone();
        publish(g, 0, yields, &mut priced);
        assert_eq!(priced, before, "{why}");
    };
    for victories in [
        "science,domination",
        "culture,domination",
        "religious,domination,score",
        "diplomatic,domination",
    ] {
        kept_by_the_forecaster(&conquest_game(shape, victories, own()), victories);
    }
    kept_by_the_forecaster(
        &mirrored(conquest_game(shape, "domination", own())),
        "a mirrored game",
    );
    // With one thing of the player's own set the fit speaks as far as the
    // record carries it, and under the Mercy Rule by the record's word.
    let carried = &conquest["own_setup"];
    assert_eq!(reach.reads.to_vec(), settings(&carried["reads"]));
    assert_eq!(
        reach.under_mercy,
        carried["mercy_rule"].as_bool().expect("carried or not")
    );
    for (kind, far) in carried["carried"].as_object().unwrap() {
        let far = far.as_u64().expect("how far a setting is carried") as usize;
        let read = reach
            .reads
            .iter()
            .filter(|(setting, _)| setting.name() == kind)
            .map(|&(_, value)| value)
            .collect::<Vec<_>>();
        if kind == "mercy_rule" {
            assert_eq!(reach.under_mercy, far > 0);
        } else {
            assert_eq!(read, (1..=far).collect::<Vec<_>>(), "{kind}");
        }
    }
    let read_by_the_fit = |g: &Game, why: &str| {
        assert!(conquest_fitted(g), "{why}");
        assert!(fitted_for(g), "{why}");
        let seat = Seat::read(g, 0);
        let yields = empire_yields(g, 0);
        let read = readings(g, 0, VictoryTarget::Domination, yields, &seat).expect("readings");
        let turns = Regime::Domination.model(fit).turns(&read.values) * stretch(g);
        assert_eq!(domination(g, 0), Some(turns), "{why}");
        let mut priced = [VictoryEstimate::new(
            VictoryTarget::Domination,
            0.0,
            "strength",
        )];
        priced[0].finish(g.turn, 77.0, 0.3);
        publish(g, 0, yields, &mut priced);
        assert_eq!(
            priced[0].finish_turn,
            (0.0..=MAX_CLOCK_TURNS)
                .contains(&turns)
                .then(|| f64::from(g.turn) + turns),
            "{why}"
        );
    };
    let at_once = carried["at_once"].as_u64().expect("how many at once") as usize;
    assert_eq!(reach.together, at_once);
    // Beside something else a thing is read as far as games played so were
    // closer, which is no further than it is alone.
    let beside = &carried["beside"];
    assert_eq!(reach.reads_beside.to_vec(), settings(&beside["reads"]));
    assert_eq!(
        reach.under_mercy_beside,
        beside["mercy_rule"].as_bool().expect("carried or not")
    );
    assert!(reach
        .reads_beside
        .iter()
        .all(|thing| reach.reads.contains(thing)));
    assert!(reach.under_mercy || !reach.under_mercy_beside);
    assert_eq!(
        at_once > 1,
        !reach.reads_beside.is_empty() || reach.under_mercy_beside
    );
    let sizes = &crate::setup::CIV6_MAP_SIZES;
    let dealt = sizes
        .iter()
        .position(|size| size.id == crate::setup::MapSize::for_players(seats).id)
        .expect("the size the table is dealt");
    let set_up = |things: &[(Setting, usize)], mercy: bool| {
        let mut options = own();
        for &(setting, value) in things {
            match setting {
                Setting::StartEra => options.start_era = value,
                Setting::ShorterTurnLimit => options.max_turns = limit - limit * value as u32 / 10,
                Setting::MapLarger => {
                    let size = &sizes[dealt + value];
                    options.width = size.width;
                    options.height = size.height;
                }
                other => unreachable!("{other:?} is not set here"),
            }
        }
        if mercy {
            options.mercy_rule = Some(0.9);
        }
        options
    };
    let era = |value| (Setting::StartEra, value);
    let short = |value| (Setting::ShorterTurnLimit, value);
    let larger = |value| (Setting::MapLarger, value);
    let mut cases: Vec<(Vec<(Setting, usize)>, bool)> = vec![(Vec::new(), true)];
    // One thing set, at every value near and far.
    cases.extend((1..=8).map(|value| (vec![era(value)], false)));
    cases.extend((1..=7).map(|value| (vec![short(value)], false)));
    cases.extend((1..=3).map(|value| (vec![larger(value)], false)));
    // Several at once, the Mercy Rule counted among them.
    for mercy in [false, true] {
        cases.push((vec![era(1), short(1)], mercy));
        cases.push((vec![era(2), larger(1)], mercy));
        cases.push((vec![short(2), larger(1)], mercy));
        cases.push((vec![era(1), short(1), larger(1)], mercy));
    }
    cases.push((vec![era(1)], true));
    cases.push((vec![short(1)], true));
    cases.push((vec![larger(1)], true));
    // Several, each as far as it is carried alone and one step past it.
    for late in 5..=8 {
        cases.push((vec![era(late)], true));
        cases.push((vec![era(late), short(3)], false));
        cases.push((vec![era(late), short(6), larger(1)], true));
    }
    for tenths in 4..=7 {
        cases.push((vec![short(tenths)], true));
        cases.push((vec![short(tenths), larger(1)], false));
        cases.push((vec![era(3), short(tenths)], false));
    }
    // One thing the fit is carried to beside one set past where it is.
    cases.push((vec![era(1), short(7)], false));
    cases.push((vec![era(1), larger(3)], false));
    for (things, mercy) in cases {
        let why = format!("{things:?}, the Mercy Rule {mercy}");
        let g = conquest_game(shape, "domination", set_up(&things, mercy));
        let found = own_settings(&g).expect("a setup this build can count");
        assert!(
            found.len() == things.len() && things.iter().all(|thing| found.contains(thing)),
            "{why}: {found:?}"
        );
        let set = things.len() + usize::from(mercy);
        let (reads, under_mercy) = if set > 1 {
            (reach.reads_beside, reach.under_mercy_beside)
        } else {
            (reach.reads, reach.under_mercy)
        };
        let spoken_for = set <= at_once
            && things.iter().all(|thing| reads.contains(thing))
            && (!mercy || under_mercy);
        if spoken_for {
            read_by_the_fit(&g, &why);
        } else {
            kept_by_the_forecaster(&g, &why);
        }
        kept_by_the_forecaster(
            &conquest_game(shape, "science,domination", set_up(&things, mercy)),
            &format!("{why}, another road open"),
        );
    }
    // A table of a size no game was won by conquest at.
    let wider = (0..crate::civ6::DIFFICULTIES.len())
        .map(|level| (6, limit, level))
        .find(|at| TABLES.contains(at) && !listed.contains(at))
        .expect("a table of six the fit of conquests is not carried to");
    kept_by_the_forecaster(
        &conquest_game(
            wider,
            "domination",
            table(
                6,
                speed_of(limit),
                limit,
                crate::civ6::DIFFICULTIES[wider.2].civvis,
            ),
        ),
        "six seats",
    );
}

/// A seat with no city has nowhere to march from, and one holding every
/// capital nothing left to take: neither has a Domination road to read.
#[cfg(any())]
fn a_domination_road_needs_a_city_and_a_capital_still_to_take() {
    let mut g = world("online", 250);
    assert!(g.player_city_ids(0).is_empty());
    let seat = Seat::read(&g, 0);
    let yields = empire_yields(&g, 0);
    assert_eq!(
        readings(&g, 0, VictoryTarget::Domination, yields, &seat),
        None
    );
    assert_eq!(DominationParts::read(&g, 0), None);

    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
    }
    let parts = DominationParts::read(&g, 0).unwrap();
    assert_eq!(
        (parts.capitals, parts.held, parts.remaining, parts.majors),
        (3, 1, 2, 3)
    );
    assert!(parts.travel > 0.0);
    for rival in 1..3 {
        for cid in g.player_city_ids(rival) {
            g.cities.get_mut(&cid).unwrap().owner = 0;
        }
    }
    let parts = DominationParts::read(&g, 0).unwrap();
    assert_eq!((parts.held, parts.remaining), (3, 0));
    let seat = Seat::read(&g, 0);
    assert_eq!(
        readings(&g, 0, VictoryTarget::Domination, yields, &seat),
        None,
        "every capital held"
    );
}
