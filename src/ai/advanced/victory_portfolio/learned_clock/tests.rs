use super::*;
use crate::game::GameOptions;
use serde_json::Value;

/// The record `tools/victory_clock_fit/fit.py` wrote beside the table.
fn record() -> Value {
    serde_json::from_str(include_str!(
        "../../../../../tools/victory_clock_fit/clock_model.json"
    ))
    .expect("clock_model.json parses")
}

/// A fit's part of the record: the engine's own games at its top, and the
/// mirrored games' under a key of their own.
fn part(record: &Value, fit: Fit) -> &Value {
    match fit {
        Fit::Played => record,
        Fit::Mirrored => &record["mirror"],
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
    for fit in Fit::ALL {
        let listed: Vec<(usize, u32, usize)> = part(&record, fit)["tables"]["published"]
            .as_array()
            .unwrap()
            .iter()
            .map(|shape| {
                let shape = numbers(shape);
                (shape[0] as usize, shape[1] as u32, shape[2] as usize)
            })
            .collect();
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
/// winner's own clock and on the soonest clock, is above zero.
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
        let held = &lent["held_out"][format!("{seats},{limit},{level}")];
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
    // A setup of the player's own: read by the fit only as far as the
    // record shows games set up so reading closer by it, and never on a
    // mirror, where none was recorded.
    let record = record();
    let carried = &record["setups"]["carried"];
    let far = |kind: &str| carried[kind].as_u64().expect("how far") as usize;
    assert_eq!(MAP_SIZES_SMALLER, far("map_size_smaller"));
    assert_eq!(MAP_SIZES_LARGER, far("map_size_larger"));
    assert_eq!(LATEST_START_ERA, far("start_era"));
    assert_eq!(
        LONGER_TURN_LIMIT,
        carried["longer_turn_limit"]
            .as_bool()
            .expect("carried or not")
    );
    assert_eq!(
        SHORTER_TURN_LIMIT,
        carried["shorter_turn_limit"]
            .as_bool()
            .expect("carried or not")
    );
    let sizes = &crate::setup::CIV6_MAP_SIZES;
    let small = sizes
        .iter()
        .position(|size| size.id == crate::setup::MapSize::for_players(6).id)
        .expect("the size six majors are dealt");
    assert_eq!(sizes[small].id, "small");
    let on = |size: &crate::setup::MapSize| {
        Game::new_with(GameOptions {
            speed: "online".into(),
            difficulty: "prince".into(),
            ..GameOptions::new(6, size.width, size.height, 914_356_900, 250, 0)
        })
    };
    let prince = (6, 250, 3);
    let mirror_read = MIRROR_TABLES.contains(&prince) || MIRROR_BORROWED_TABLES.contains(&prince);
    for (place, size) in sizes.iter().enumerate().take(small + 4) {
        if size.max_players < 6 {
            continue;
        }
        let kept = if place < small {
            small - place <= MAP_SIZES_SMALLER
        } else {
            place - small <= MAP_SIZES_LARGER
        };
        let g = on(size);
        assert_eq!(fitted_for(&g), kept, "six majors on {}", size.id);
        assert_eq!(
            fitted_for(&mirrored(g)),
            mirror_read && place == small,
            "{}",
            size.id
        );
    }
    let no_size = Game::new_with(GameOptions {
        speed: "online".into(),
        ..GameOptions::new(6, 58, 36, 914_356_900, 250, 0)
    });
    assert!(!fitted_for(&no_size), "a map of none of the game's sizes");
    for era in 1..=crate::setup::last_start_era() {
        let later_start = Game::new_with(GameOptions {
            start_era: era,
            ..stock()
        });
        assert_eq!(later_start.start_era, era);
        assert_eq!(
            fitted_for(&later_start),
            era <= LATEST_START_ERA,
            "era {era}"
        );
        assert!(!fitted_for(&mirrored(later_start)));
    }
    let cut_short = Game::new_with(table(6, "online", 120, "prince"));
    assert_eq!(cut_short.game_speed.turn_limit(), 250);
    assert_eq!(fitted_for(&cut_short), SHORTER_TURN_LIMIT);
    assert!(!fitted_for(&mirrored(cut_short)));
    let played_long = Game::new_with(table(6, "online", 400, "prince"));
    assert_eq!(played_long.game_speed.turn_limit(), 250);
    assert_eq!(fitted_for(&played_long), LONGER_TURN_LIMIT);
    assert!(!fitted_for(&mirrored(played_long)));
    // Several things of the player's own at once, each carried alone: read
    // by the fit as many at a time as the record shows games set up so
    // reading closer by it.
    assert_eq!(
        OWN_SETTINGS_TOGETHER as u64,
        record["setups"]["together"]["carried"]
            .as_u64()
            .expect("how many at once")
    );
    assert!((1..=3).contains(&OWN_SETTINGS_TOGETHER));
    let options = |era: usize, limit: u32, size: &crate::setup::MapSize| GameOptions {
        speed: "online".into(),
        difficulty: "prince".into(),
        start_era: era,
        ..GameOptions::new(6, size.width, size.height, 914_356_900, limit, 0)
    };
    let larger = &sizes[small + MAP_SIZES_LARGER.min(1)];
    let smaller = &sizes[small - MAP_SIZES_SMALLER.min(1)];
    let era = LATEST_START_ERA.min(1);
    let limit = if LONGER_TURN_LIMIT { 400 } else { 250 };
    for (era, limit, size) in [
        (era, 250, larger),
        (era, 250, smaller),
        (era, limit, &sizes[small]),
        (0, limit, larger),
        (0, limit, smaller),
        (era, limit, larger),
        (era, limit, smaller),
    ] {
        let set = usize::from(era != 0)
            + usize::from(limit != 250)
            + usize::from(size.id != sizes[small].id);
        let several = Game::new_with(options(era, limit, size));
        assert_eq!((several.start_era, several.max_turns), (era, limit));
        assert_eq!(
            fitted_for(&several),
            set <= OWN_SETTINGS_TOGETHER,
            "era {era}, {limit} turns, {}",
            size.id
        );
        if set > 0 {
            assert!(!fitted_for(&mirrored(several)));
        }
    }
    // One of them past where it is carried alone keeps the forecaster,
    // however many at once are carried.
    let too_late = Game::new_with(options(LATEST_START_ERA + 1, limit, larger));
    assert!(!fitted_for(&too_late));
    let too_large = &sizes[small + MAP_SIZES_LARGER + 1];
    assert!(!fitted_for(&Game::new_with(options(era, 250, too_large))));
    // The rules a setup can change. Each is read by the fit as far as the
    // record shows games played under it reading closer, on a board set
    // up as recorded, and never on a mirror.
    let rules = &record["setups"];
    assert_eq!(
        MOST_VICTORIES_NEEDED as u64,
        rules["carried"]["required_victories"]
            .as_u64()
            .expect("how many victories needed")
    );
    assert_eq!(
        TEAMS,
        rules["carried"]["teams"].as_bool().expect("teams or not")
    );
    assert_eq!(
        MERCY_RULE,
        rules["mercy_rule"]["carried"]
            .as_bool()
            .expect("the Mercy Rule or not")
    );
    assert!(MOST_VICTORIES_NEEDED >= 1);
    for needed in 2..=4 {
        let several = Game::new_with(GameOptions {
            required_victory_types: needed,
            ..stock()
        });
        assert_eq!(several.effective_required_victories(), needed);
        assert_eq!(
            fitted_for(&several),
            needed <= MOST_VICTORIES_NEEDED,
            "{needed} victories needed"
        );
        assert!(!fitted_for(&mirrored(several)));
    }
    let dealt = vec![Some(0), Some(0), Some(1), Some(1), Some(2), Some(2)];
    let teams = Game::new_with(GameOptions {
        teams: dealt.clone(),
        ..stock()
    });
    assert_eq!(fitted_for(&teams), TEAMS);
    assert!(!fitted_for(&mirrored(teams)));
    // A rule of the player's own on a board of the player's own: no game
    // was played so.
    let teams_on_a_larger_map = Game::new_with(GameOptions {
        teams: dealt.clone(),
        ..options(0, 250, larger)
    });
    assert!(!fitted_for(&teams_on_a_larger_map));
    let two_from_a_later_era = Game::new_with(GameOptions {
        required_victory_types: 2,
        ..options(era, 250, &sizes[small])
    });
    assert_eq!(
        fitted_for(&two_from_a_later_era),
        era == 0 && MOST_VICTORIES_NEEDED >= 2
    );
    let teams_needing_two = Game::new_with(GameOptions {
        teams: dealt,
        required_victory_types: 2,
        ..stock()
    });
    assert!(!fitted_for(&teams_needing_two));
    // The Mercy Rule ends a game and changes nothing before: a game under
    // it is read as the same game without it is, whatever else is set.
    let mercy = Game::new_with(GameOptions {
        mercy_rule: Some(0.9),
        ..stock()
    });
    assert_eq!(fitted_for(&mercy), MERCY_RULE);
    assert!(!fitted_for(&mirrored(mercy)));
    for (era, limit, size) in [
        (era, 250, larger),
        (0, limit, smaller),
        (2, 250, &sizes[small]),
    ] {
        let plain = Game::new_with(options(era, limit, size));
        let under_the_rule = Game::new_with(GameOptions {
            mercy_rule: Some(0.9),
            ..options(era, limit, size)
        });
        assert_eq!(
            fitted_for(&under_the_rule),
            MERCY_RULE && fitted_for(&plain),
            "era {era}, {limit} turns, {}",
            size.id
        );
    }
    let handicapped = Game::new_with(GameOptions {
        seat_cheat_levels: [(1, 5)].into_iter().collect(),
        ..stock()
    });
    assert!(!fitted_for(&handicapped));
    let mut unnamed = Game::new_with(stock());
    unnamed.difficulty = "impossible".into();
    assert!(!fitted_for(&unnamed));
}

/// Every regime ends with the table's shape, so one fit can tell a duel from
/// a table of twelve and a Marathon game from an Online one.
#[cfg(any())]
fn every_regime_reads_the_tables_shape_last() {
    for regime in Regime::ALL {
        let names = regime.readings();
        assert_eq!(
            names[names.len() - TABLE_READINGS.len()..],
            TABLE_READINGS,
            "{}",
            regime.name()
        );
    }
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
