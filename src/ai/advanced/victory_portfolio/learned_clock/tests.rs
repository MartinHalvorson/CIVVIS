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

fn table(seats: usize, speed: &str, limit: u32) -> Game {
    Game::new_with(GameOptions {
        speed: speed.into(),
        ..GameOptions::new(seats, 60, 38, 914_356_900, limit, 0)
    })
}

/// The recorded games were all played by the engine, six majors at Online
/// speed and Prince. On four seats, on eight, at Standard speed and at Deity
/// the same fit was no closer to the real ending than the forecaster, so it
/// is published at no other size, speed or difficulty.
#[test]
fn the_fit_speaks_only_for_a_game_at_the_recorded_table() {
    let record = record();
    assert_eq!(record["table"]["seats"].as_u64(), Some(FITTED_SEATS as u64));
    assert_eq!(
        record["table"]["turn_limit"].as_f64(),
        Some(FITTED_TURN_LIMIT)
    );
    assert_eq!(
        record["table"]["difficulty"].as_str(),
        Some(FITTED_DIFFICULTY)
    );
    let harder = Game::new_with(GameOptions {
        speed: "online".into(),
        difficulty: "deity".into(),
        ..GameOptions::new(FITTED_SEATS, 60, 38, 914_356_900, 250, 0)
    });
    assert!(!fitted_for(&harder));
    assert!(fitted_for(&table(FITTED_SEATS, "online", 250)));
    assert!(!fitted_for(&table(4, "online", 250)));
    assert!(!fitted_for(&table(8, "online", 250)));
    assert!(!fitted_for(&table(FITTED_SEATS, "quick", 330)));
    assert!(!fitted_for(&table(FITTED_SEATS, "standard", 500)));
    let mut short = table(FITTED_SEATS, "online", 250);
    short.players[5].alive = false;
    assert!(fitted_for(&short), "a seat lost is still a seat dealt");
    let mut mirrored = table(FITTED_SEATS, "online", 250);
    std::sync::Arc::make_mut(&mut mirrored.observed_public_empire_stats)
        .entry(1)
        .or_default();
    assert!(
        !fitted_for(&mirrored),
        "a host's game is not a recorded one"
    );
}

#[test]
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
        let model = regime.model();
        let fitted = &record["models"][regime.name()];
        if fitted.is_null() {
            assert!(!model.fitted(), "{}", regime.name());
            continue;
        }
        let index: Vec<usize> = fitted["index"]
            .as_array()
            .unwrap()
            .iter()
            .map(|slot| slot.as_u64().unwrap() as usize)
            .collect();
        assert_eq!(model.index, index, "{}", regime.name());
        assert_eq!(model.low, numbers(&fitted["low"]), "{}", regime.name());
        assert_eq!(model.high, numbers(&fitted["high"]), "{}", regime.name());
        assert_eq!(model.mean, numbers(&fitted["mean"]), "{}", regime.name());
        assert_eq!(model.scale, numbers(&fitted["scale"]), "{}", regime.name());
        assert_eq!(
            model.linear,
            numbers(&fitted["linear"]),
            "{}",
            regime.name()
        );
        assert_eq!(model.out, numbers(&fitted["out"]), "{}", regime.name());
        assert_eq!(
            Some(model.bias),
            fitted["bias"].as_f64(),
            "{}",
            regime.name()
        );
        let rows = fitted["hidden"].as_array().unwrap();
        assert_eq!(model.hidden.len(), rows.len(), "{}", regime.name());
        for (row, recorded) in model.hidden.iter().zip(rows) {
            assert_eq!(*row, numbers(recorded), "{}", regime.name());
        }
    }
}

#[test]
fn every_fitted_model_fits_its_regime() {
    for regime in Regime::ALL {
        let model = regime.model();
        let used = model.index.len();
        assert!(
            model
                .index
                .iter()
                .all(|slot| *slot < regime.readings().len()),
            "{}",
            regime.name()
        );
        for part in [model.low, model.high, model.mean, model.scale, model.linear] {
            assert_eq!(part.len(), used, "{}", regime.name());
        }
        assert!(
            model.scale.iter().all(|scale| *scale > 0.0),
            "{}",
            regime.name()
        );
        assert_eq!(model.hidden.len(), model.out.len(), "{}", regime.name());
        assert!(
            model.hidden.iter().all(|row| row.len() == used + 1),
            "{}: a hidden row is a weight for each reading and a bias",
            regime.name()
        );
    }
}

/// The fit's own arithmetic and this build's agree on rows the fit recorded.
#[test]
fn the_recorded_rows_read_the_same_here() {
    let record = record();
    let checks = record["checks"].as_array().unwrap();
    assert!(checks.len() >= 20, "{} rows recorded", checks.len());
    for check in checks {
        let name = check["regime"].as_str().unwrap();
        let regime = Regime::ALL
            .into_iter()
            .find(|regime| regime.name() == name)
            .unwrap();
        let expected = check["turns"].as_f64().unwrap();
        let read = regime.model().turns(&numbers(&check["readings"]));
        assert!(
            (read - expected).abs() <= 1e-9 * (1.0 + expected),
            "{name}: {read} against the fit's {expected}"
        );
    }
}

#[test]
fn a_reading_past_the_recorded_range_is_held_at_its_edge() {
    for regime in Regime::ALL {
        let model = regime.model();
        if !model.fitted() {
            continue;
        }
        let width = regime.readings().len();
        let mut edge = vec![0.0; width];
        for (slot, reading) in model.index.iter().enumerate() {
            edge[*reading] = model.high[slot];
        }
        let far = vec![1.0e12; width];
        assert_eq!(model.turns(&far), model.turns(&edge), "{}", regime.name());
        assert!(
            model.turns(&vec![f64::NAN; width]).is_finite(),
            "{}",
            regime.name()
        );
    }
}

#[test]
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

#[test]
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
        readings(&g, 0, VictoryTarget::Domination, yields, &seat),
        None
    );
}
