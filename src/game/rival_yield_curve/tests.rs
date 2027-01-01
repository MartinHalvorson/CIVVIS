use super::*;
use crate::game::GameOptions;

/// Three seats at Deity, one city each, at Online turn 100. Seat 0 is ours.
fn field(on: bool) -> Game {
    let mut options = GameOptions::new(3, 44, 26, 88_231, 250, 0);
    options.speed = "online".to_string();
    options.difficulty = "deity".to_string();
    options.handicap_exempt.insert(0);
    options.ai_yield_curve = on.then(Default::default);
    let mut g = Game::new_with(options);
    for pid in 0..3 {
        let at = g
            .units
            .values()
            .find(|unit| unit.owner == pid && unit.kind == "settler")
            .map(|unit| unit.pos)
            .expect("a settler");
        let cid = g.found_city_for(pid, at, None);
        g.cities.get_mut(&cid).unwrap().pop = 4 + pid as i32;
    }
    g.turn = 100;
    g
}

fn a_citizen(g: &Game, pid: usize) -> [f64; 3] {
    let (mut made, mut citizens) = ([0.0; 3], 0.0);
    for cid in g.player_city_ids(pid) {
        let yields = g.city_yields(cid);
        for (sum, one) in made
            .iter_mut()
            .zip([yields.production, yields.science, yields.culture])
        {
            *sum += one;
        }
        citizens += f64::from(g.cities[&cid].pop);
    }
    made.map(|sum| sum / citizens)
}

#[test]
fn the_curve_is_straight_between_two_marks_and_flat_past_the_last() {
    assert_eq!(
        live_yields(7, 29.0, false),
        None,
        "nothing measured that early"
    );
    assert_eq!(live_yields(7, 100.0, false), Some([3.89, 2.46, 2.48]));
    let between = live_yields(7, 90.0, false).unwrap();
    assert!((between[0] - (3.54 + 3.89) / 2.0).abs() < 1e-9);
    assert_eq!(live_yields(7, 400.0, false), live_yields(7, 225.0, false));
    let (king, emperor, deity) = (
        live_yields(4, 100.0, false).unwrap()[0],
        live_yields(5, 100.0, false).unwrap()[0],
        live_yields(7, 100.0, false).unwrap()[0],
    );
    assert!(king < emperor && emperor < deity);
}

#[test]
fn the_field_comes_to_what_live_rivals_make_a_citizen() {
    let mut g = field(true);
    let ours = a_citizen(&g, 0);
    for _ in 0..40 {
        g.follow_live_yields();
    }
    let live = live_yields(7, 100.0, false).unwrap();
    let citizens = [1, 2].map(|pid| {
        g.player_city_ids(pid)
            .iter()
            .map(|cid| f64::from(g.cities[cid].pop))
            .sum::<f64>()
    });
    let (one, two) = (a_citizen(&g, 1), a_citizen(&g, 2));
    let factors = g.ai_yield_curve.unwrap();
    for (i, factor) in [factors.production, factors.science, factors.culture]
        .into_iter()
        .enumerate()
    {
        let made = (one[i] * citizens[0] + two[i] * citizens[1]) / (citizens[0] + citizens[1]);
        assert!(
            (made - live[i]).abs() < 0.02 * live[i] || factor == BOUNDS.0 || factor == BOUNDS.1,
            "yield {i}: {made} against {} at factor {factor}",
            live[i]
        );
    }
    assert_ne!(factors, RivalYieldCurve::default());
    assert_eq!(a_citizen(&g, 0), ours, "our own seat is not a rival");
}

#[test]
fn rhai_rivals_follow_their_own_curve() {
    assert_eq!(live_yields(7, 100.0, true), Some([5.12, 1.73, 1.58]));
    // Prince has its own reading, and a level below it plays that one.
    assert_eq!(live_yields(3, 100.0, true), Some([2.28, 1.24, 0.73]));
    assert_eq!(live_yields(0, 100.0, true), live_yields(3, 100.0, true));
    assert_eq!(live_yields(3, 100.0, false), Some([1.98, 1.64, 1.44]));
    // Between: the unmodded AI there, moved by what RHAI changes at Deity.
    let king = live_yields(4, 100.0, true).unwrap();
    assert!((king[1] - 1.75 * 1.73 / 2.46).abs() < 1e-9);
    let factors = |curve: RivalYieldCurve| {
        let mut g = field(true);
        g.ai_yield_curve = Some(curve);
        g.follow_live_yields();
        g.ai_yield_curve.unwrap()
    };
    let (unmodded, rhai) = (
        factors(RivalYieldCurve::default()),
        factors(RivalYieldCurve::of_rhai()),
    );
    assert!(rhai.rhai && !unmodded.rhai);
    assert!(rhai.production > unmodded.production);
    assert!(rhai.science < unmodded.science);
    assert!(rhai.culture < unmodded.culture);
    // An unmodded field is written as it was before RHAI had a curve.
    let written = serde_json::to_string(&unmodded).unwrap();
    assert!(!written.contains("rhai"), "{written}");
}

#[test]
fn rhai_in_a_duel_makes_more_production_late_and_less_culture() {
    let six = |order, turn| live_yields(order, turn, true).unwrap();
    let duel = |order, turn| live_yields_of(order, turn, true, 2).unwrap();
    for order in 4..=7 {
        assert_eq!(duel(order, 100.0)[0], six(order, 100.0)[0]);
        assert_eq!(duel(order, 150.0)[0], six(order, 150.0)[0] * 1.4);
        assert!(duel(order, 80.0)[2] < 0.8 * six(order, 80.0)[2]);
        assert_eq!(live_yields_of(order, 400.0, true, 2), {
            let last = six(order, 400.0);
            Some([last[0] * 1.32, last[1] * 0.92, last[2] * 0.83])
        });
    }
    assert_eq!(
        duel(3, 150.0),
        six(3, 150.0),
        "Prince lies on its own curve"
    );
    for (rhai, majors) in [(true, 6), (false, 2)] {
        assert_eq!(
            live_yields_of(5, 150.0, rhai, majors),
            live_yields(5, 150.0, rhai),
            "six players, or the unmodded AI"
        );
    }
    assert_eq!(live_yields_of(5, 29.0, true, 2), None);
}

#[test]
fn a_game_without_it_is_as_it_was() {
    let mut g = field(false);
    let before = g.handicap_yield_pct(1);
    g.follow_live_yields();
    assert_eq!(g.handicap_yield_pct(1), before);
    assert_eq!(g.ai_yield_curve, None);
    assert!(!serde_json::to_string(&g)
        .unwrap()
        .contains("ai_yield_curve"));
}

#[test]
fn it_waits_for_the_first_mark_and_survives_a_save() {
    let mut g = field(true);
    g.turn = 20;
    g.follow_live_yields();
    assert_eq!(g.ai_yield_curve, Some(RivalYieldCurve::default()));
    g.turn = 100;
    g.follow_live_yields();
    let restored: Game = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
    assert_eq!(restored.ai_yield_curve, g.ai_yield_curve);
    assert_eq!(restored.handicap_yield_pct(1), g.handicap_yield_pct(1));
}

#[test]
fn rivals_draw_the_visitors_live_ones_do_and_we_draw_our_own() {
    let mut g = field(true);
    for pid in 0..3 {
        // A Holy City each: 8 Tourism whatever the city makes.
        g.players[pid].holy_city = g.player_city_ids(pid).first().copied();
    }
    let ours = g.tourism_per_turn(0);
    assert!(ours > 0.0);
    for _ in 0..40 {
        g.follow_live_yields();
    }
    // Seats 1 and 2 have 5 and 6 citizens. The turn is read on the Online
    // scale, so ask for the pace a turn either side of 100.
    let made = (g.tourism_per_turn(1) + g.tourism_per_turn(2)) / 11.0;
    let (low, high) = (live_tourism(7, 99.0), live_tourism(7, 102.0));
    assert!(
        low.unwrap() < made && made < high.unwrap(),
        "{made} a citizen against {low:?} to {high:?}"
    );
    assert_ne!(g.live_tourism_factor(1), 1.0);
    assert_eq!(g.tourism_per_turn(0), ours, "our own seat is not a rival");
    assert_eq!(g.live_tourism_factor(0), 1.0);
}

#[test]
fn a_field_of_rhai_draws_the_visitors_live_rhai_does() {
    let mut g = field(true);
    g.ai_yield_curve = Some(RivalYieldCurve::of_rhai());
    for pid in 0..3 {
        // A Holy City each: 8 Tourism whatever the city makes.
        g.players[pid].holy_city = g.player_city_ids(pid).first().copied();
    }
    let ours = g.tourism_per_turn(0);
    for _ in 0..40 {
        g.follow_live_yields();
    }
    // Seats 1 and 2 have 5 and 6 citizens, and the turn is read on the Online
    // scale: ask for RHAI's pace a turn either side of 100.
    let made = (g.tourism_per_turn(1) + g.tourism_per_turn(2)) / 11.0;
    let (low, high) = (rhai_tourism(7, 99.0), rhai_tourism(7, 102.0));
    assert!(
        low.unwrap() < made && made < high.unwrap(),
        "{made} a citizen against {low:?} to {high:?}"
    );
    assert!(
        made < live_tourism(7, 99.0).unwrap(),
        "RHAI draws fewer visitors than the unmodded AI at turn 100"
    );
    assert_eq!(g.tourism_per_turn(0), ours, "our own seat is not a rival");
}

#[test]
fn below_deity_a_field_of_rhai_keeps_its_own_tourism() {
    let mut g = field(true);
    g.difficulty = "immortal".to_string();
    g.ai_yield_curve = Some(RivalYieldCurve::of_rhai());
    g.players[1].holy_city = g.player_city_ids(1).first().copied();
    for _ in 0..5 {
        g.follow_live_yields();
    }
    let curve = g.ai_yield_curve.unwrap();
    assert_eq!(curve.tourism, 1.0, "RHAI's Tourism is read at Deity alone");
    assert_ne!(curve.production, 1.0, "its yields still follow RHAI's");
}

#[test]
fn rhai_tourism_is_straight_between_two_marks_and_flat_past_the_last() {
    assert_eq!(rhai_tourism(7, 39.0), None, "the median game has none yet");
    assert_eq!(rhai_tourism(6, 100.0), None, "unread below Deity");
    assert_eq!(rhai_tourism(7, 100.0), Some(0.82));
    let between = rhai_tourism(7, 90.0).unwrap();
    assert!((between - (0.52 + 0.82) / 2.0).abs() < 1e-9);
    assert_eq!(rhai_tourism(7, 400.0), Some(3.41));
    let pace = [40.0, 60.0, 100.0, 150.0, 175.0].map(|turn| rhai_tourism(7, turn).unwrap());
    assert!(pace.windows(2).all(|two| two[0] < two[1]), "{pace:?}");
}

#[test]
fn the_tourism_marks_rise_with_the_level() {
    assert_eq!(live_tourism(7, 29.0), None, "nothing measured that early");
    let pace = [3, 4, 5, 6, 7].map(|order| live_tourism(order, 150.0).unwrap());
    assert!(pace.windows(2).all(|two| two[0] < two[1]), "{pace:?}");
}

#[test]
fn a_save_from_before_the_tourism_factor_reads_one() {
    let old: RivalYieldCurve =
        serde_json::from_str(r#"{"production":1.5,"science":0.8,"culture":0.9}"#).unwrap();
    assert_eq!(old.tourism, 1.0);
}

/// A game of six at `level`, seat 0 ours, whose rivals play RHAI v5 and differ.
fn six_unlike_rivals(level: &str, seed: u64) -> Game {
    let mut options = GameOptions::new(6, 60, 38, 88_231, 250, 0);
    options.speed = "online".to_string();
    options.difficulty = level.to_string();
    options.handicap_exempt.insert(0);
    options.ai_yield_curve = Some(RivalYieldCurve::of_rhai().with_unlike_rivals(seed));
    Game::new_with(options)
}

#[test]
fn the_rivals_of_a_deity_game_part_in_culture_and_twice_over_in_tourism() {
    for seed in [0, 5, 10, 15, 20] {
        let mut g = six_unlike_rivals("deity", seed);
        let shares = |g: &Game| [1, 2, 3, 4, 5].map(|pid| g.culture_share(pid));
        // The curve reads turn 39 as 39.4 and turn 74 as 74.7: they part from
        // 40 to 110.
        g.turn = 39;
        g.follow_live_yields();
        assert_eq!(shares(&g), [1.0; 5], "alike so far");
        g.turn = 74;
        g.follow_live_yields();
        let halfway = shares(&g);
        let parted = g.ai_yield_curve.unwrap().parted;
        assert!((parted - 0.5).abs() < 0.01, "half of the way: {parted}");
        g.turn = 110;
        g.follow_live_yields();
        let all = shares(&g);
        for (half, all) in halfway.iter().zip(all) {
            assert!((half - (1.0 + (all - 1.0) * parted)).abs() < 1e-9);
        }
        let mut dealt = all;
        dealt.sort_by(f64::total_cmp);
        assert_eq!(dealt, CULTURE_SHARES, "each rival has a place of its own");
        assert_eq!(all[0], CULTURE_SHARES[(seed / 5) as usize]);
        let field = g.ai_yield_curve.unwrap().tourism;
        for (pid, share) in (1..6).zip(all) {
            let tourism = g.live_tourism_factor(pid);
            let run = g.runaway_factor(pid);
            assert!((tourism - field * share * share * run).abs() < 1e-9);
        }
        assert_eq!(g.culture_share(0), 1.0, "our seat is no rival");
        assert_eq!(g.live_tourism_factor(0), 1.0);
    }
}

#[test]
fn rivals_part_at_deity_alone_and_only_when_asked() {
    let mut lower = six_unlike_rivals("emperor", 0);
    let mut alike = six_unlike_rivals("deity", 0);
    alike.ai_yield_curve = Some(RivalYieldCurve::of_rhai());
    for g in [&mut lower, &mut alike] {
        g.turn = 110;
        g.follow_live_yields();
        assert!((1..6).all(|pid| g.culture_share(pid) == 1.0));
    }
}

#[test]
fn each_deity_game_is_dealt_a_field_level_that_its_seed_alone_decides() {
    let dealt = |seed| RivalYieldCurve::of_rhai().with_unlike_rivals(seed);
    assert_eq!(dealt(7), dealt(7), "both arms of a pair meet one field");
    let games: Vec<[f64; 2]> = (0..1_000).map(|seed| dealt(seed).levels).collect();
    for which in 0..2 {
        for level in LEVELS {
            let share = games.iter().filter(|game| game[which] == level).count();
            assert!((70..=130).contains(&share), "a tenth each: {share}");
        }
    }
    let together: f64 = games.iter().map(|game| game[0] * game[1]).sum();
    assert!(
        (together / 1_000.0).abs() < 0.1,
        "one says nothing of the other"
    );
    assert_eq!(RivalYieldCurve::of_rhai().field_levels(false), [1.0; 3]);
}

#[test]
fn a_field_follows_the_live_curve_times_its_own_level() {
    let mut g = field(true);
    // Four majors or more at Deity against RHAI is what was read.
    let mut six = six_unlike_rivals("deity", 0);
    for pid in 0..6 {
        let at = six
            .units
            .values()
            .find(|unit| unit.owner == pid && unit.kind == "settler")
            .map(|unit| unit.pos)
            .expect("a settler");
        let cid = six.found_city_for(pid, at, None);
        six.cities.get_mut(&cid).unwrap().pop = 6;
    }
    let mut curve = six.ai_yield_curve.unwrap();
    curve.levels = [1.036, -1.036];
    six.ai_yield_curve = Some(curve);
    for game in [&mut g, &mut six] {
        game.turn = 100;
        for _ in 0..40 {
            game.follow_live_yields();
        }
    }
    let live = live_yields(7, 100.0, true).unwrap();
    let made = [1, 2, 3, 4, 5].map(|pid| a_citizen(&six, pid));
    let mean = |i: usize| made.iter().map(|one| one[i]).sum::<f64>() / 5.0;
    let [science, culture, tourism] = curve.field_levels(false);
    assert!(science > 1.2 && culture < 0.8 && tourism < culture);
    assert!(
        (mean(1) / (live[1] * science) - 1.0).abs() < 0.02,
        "Science"
    );
    assert!(
        (mean(2) / (live[2] * culture) - 1.0).abs() < 0.02,
        "Culture"
    );
    assert_eq!(g.ai_yield_curve.unwrap().levels, [0.0; 2]);
}

/// A game of six unlike rivals in which every seat holds a city of six with a
/// Holy City's Tourism, and a rival starts to run away on `from`.
fn six_with_a_runaway(level: &str, from: Option<u8>) -> Game {
    let mut g = six_unlike_rivals(level, 0);
    for pid in 0..6 {
        let at = g
            .units
            .values()
            .find(|unit| unit.owner == pid && unit.kind == "settler")
            .map(|unit| unit.pos)
            .expect("a settler");
        let cid = g.found_city_for(pid, at, None);
        g.cities.get_mut(&cid).unwrap().pop = 6;
        g.players[pid].holy_city = Some(cid);
    }
    let mut curve = g.ai_yield_curve.unwrap();
    curve.levels = [0.0; 2];
    curve.runaway_from = from;
    g.ai_yield_curve = Some(curve);
    g
}

#[test]
fn three_deity_games_in_ten_are_dealt_a_runaway_that_the_seed_alone_decides() {
    let dealt = |seed| {
        RivalYieldCurve::of_rhai()
            .with_unlike_rivals(seed)
            .runaway_from
    };
    let games: Vec<_> = (0..1_000).map(dealt).collect();
    for start in [70, 100, 130] {
        let share = games.iter().filter(|&&from| from == Some(start)).count();
        assert!((70..=130).contains(&share), "a tenth each: {share}");
    }
    assert!((0..50).all(|seed| dealt(seed) == dealt(seed)));
    assert_eq!(
        RivalYieldCurve::of_rhai().runaway_from,
        None,
        "only if asked"
    );
    let old: RivalYieldCurve =
        serde_json::from_str(r#"{"production":1.5,"science":0.8,"culture":0.9}"#).unwrap();
    assert_eq!((old.runaway_from, old.runaway, old.run), (None, None, 0.0));
}

#[test]
fn the_rival_that_makes_the_most_culture_runs_away_and_stays_the_runaway() {
    let mut g = six_with_a_runaway("deity", Some(90));
    let runaway = |g: &Game| g.ai_yield_curve.unwrap().runaway.map(usize::from);
    let largest = 3;
    let cid = g.player_city_ids(largest)[0];
    g.cities.get_mut(&cid).unwrap().pop = 30;
    // Turn 89 is 89.9 on the curve's scale.
    g.turn = 89;
    g.follow_live_yields();
    assert_eq!(runaway(&g), None, "not before its turn");
    g.turn = 92;
    g.follow_live_yields();
    assert_eq!(runaway(&g), Some(largest));
    g.cities.get_mut(&cid).unwrap().pop = 1;
    g.turn = 125;
    g.follow_live_yields();
    assert_eq!(runaway(&g), Some(largest), "picked once");
    for pid in 0..6 {
        let factor = if pid == largest { RUNAWAY } else { 1.0 };
        assert_eq!(g.runaway_factor(pid), factor);
    }
    for (level, from) in [("emperor", Some(70)), ("deity", None)] {
        let mut without = six_with_a_runaway(level, from);
        without.turn = 125;
        without.follow_live_yields();
        assert_eq!(runaway(&without), None, "{level}, {from:?}");
    }
}

#[test]
fn a_runaways_neighbours_make_what_the_field_does() {
    let made = |from: Option<u8>| {
        let mut g = six_with_a_runaway("deity", from);
        g.turn = 110;
        for _ in 0..40 {
            g.follow_live_yields();
        }
        let runaway = g.ai_yield_curve.unwrap().runaway.map(usize::from);
        (runaway, [1, 2, 3, 4, 5].map(|pid| g.tourism_per_turn(pid)))
    };
    let ((runaway, with), (none, without)) = (made(Some(70)), made(None));
    assert_eq!(none, None);
    let runaway = runaway.expect("one runs away");
    for (pid, (with, without)) in (1..6).zip(with.into_iter().zip(without)) {
        let expected = if pid == runaway { RUNAWAY } else { 1.0 } / NO_RUNAWAY;
        assert!(
            (with / without / expected - 1.0).abs() < 0.02,
            "{with} against {without}, expected {expected} times"
        );
    }
}

/// At Emperor among ten, RHAI has the filmed table's yields and Tourism; at
/// another level, among six or without the mod it keeps the curves it had.
#[test]
fn rhai_at_a_table_of_ten_follows_the_filmed_one() {
    assert_eq!(live_yields_of(5, 100.0, true, 10), Some([8.60, 1.64, 1.22]));
    assert_eq!(
        live_yields_of(5, 29.0, true, 10),
        None,
        "nothing measured that early"
    );
    assert_eq!(
        live_yields_of(5, 100.0, true, 6),
        live_yields(5, 100.0, true)
    );
    assert_eq!(
        live_yields_of(7, 100.0, true, 10),
        live_yields(7, 100.0, true)
    );
    assert_eq!(
        live_yields_of(5, 100.0, false, 10),
        live_yields(5, 100.0, false)
    );
    assert_eq!(on_marks(&RHAI_TOURISM_AMONG_TEN, 39.0), None);
    let between = on_marks(&RHAI_TOURISM_AMONG_TEN, 105.0).unwrap();
    assert!((between - 0.87).abs() < 1e-9, "{between}");
    assert_eq!(on_marks(&RHAI_TOURISM_AMONG_TEN, 300.0), Some(4.80));
}

/// A table of ten at Emperor: seats 0 to 4 ours, the other five RHAI, with one
/// city each and `citizens` in them.
fn ten_with(citizens: [i32; 5]) -> Game {
    let mut options = GameOptions::new(10, 84, 54, 88_231, 250, 0);
    options.speed = "online".to_string();
    options.difficulty = "emperor".to_string();
    options.handicap_exempt.extend(0..5);
    options.ai_yield_curve = Some(RivalYieldCurve::of_rhai());
    let mut g = Game::new_with(options);
    for pid in 0..10 {
        let at = g
            .units
            .values()
            .find(|unit| unit.owner == pid && unit.kind == "settler")
            .map(|unit| unit.pos)
            .expect("a settler");
        let cid = g.found_city_for(pid, at, None);
        g.cities.get_mut(&cid).unwrap().pop = pid.checked_sub(5).map_or(5, |i| citizens[i]);
    }
    g
}

fn science_shares(g: &Game) -> [f64; SEATS] {
    let shares = g.ai_yield_curve.unwrap().shares;
    shares.map_or([1.0; SEATS], |[science, ..]| science)
}

fn science_of(g: &Game, pid: usize) -> f64 {
    g.player_city_ids(pid)
        .into_iter()
        .map(|cid| g.city_yields(cid).science)
        .sum()
}

/// From turn 60 on the five rivals of a table of ten are drawn together in
/// Science: the leader leads by less, and the field still makes the filmed total.
#[test]
fn no_rival_at_a_table_of_ten_runs_away_with_science() {
    let mut g = ten_with([4, 5, 6, 8, 30]);
    let lead = |g: &Game| {
        let made = [5, 6, 7, 8, 9].map(|pid| science_of(g, pid));
        (made[4] / (made.iter().sum::<f64>() / 5.0), made)
    };
    g.turn = 50;
    for _ in 0..30 {
        g.follow_live_yields();
    }
    assert_eq!(science_shares(&g), [1.0; SEATS], "too early");
    let (alone, _) = lead(&g);
    g.turn = 100;
    for _ in 0..30 {
        g.follow_live_yields();
    }
    let (drawn, made) = lead(&g);
    assert!(drawn < alone - 0.3, "{drawn} of the mean, {alone} alone");
    assert!(
        made[4] > made[3] && made[3] > made[0],
        "the order stays: {made:?}"
    );
    let citizens = f64::from(4 + 5 + 6 + 8 + 30);
    let level = g.ai_yield_curve.unwrap().field_levels(true)[0];
    let a_citizen = made.iter().sum::<f64>() / citizens;
    let want = live_yields_of(5, 99.0, true, 10).unwrap()[1] * level;
    assert!(
        (a_citizen / want - 1.0).abs() < 0.03,
        "{a_citizen} for {want}"
    );
    for shares in g.ai_yield_curve.unwrap().shares.unwrap() {
        assert_eq!(shares[..5], [1.0; 5], "our seats keep their own");
    }
    let saved = serde_json::to_string(&g.ai_yield_curve).unwrap();
    let back: Option<RivalYieldCurve> = serde_json::from_str(&saved).unwrap();
    assert_eq!(back, g.ai_yield_curve);
}

#[test]
fn the_shares_of_science_keep_the_total_and_the_order() {
    let made = [0.0, 0.0, 50.0, 100.0, 400.0];
    let shares = evened(&made, [1.0; SEATS], 0.5);
    let after = [2, 3, 4].map(|seat| made[seat] * shares[seat]);
    assert!((after.iter().sum::<f64>() - 550.0).abs() < 1e-9);
    assert!((after[2] / after[0] - 8.0_f64.sqrt()).abs() < 1e-9);
    assert_eq!(shares[0], 1.0, "a seat that makes none keeps its own");
    // Asked again of what they now make, the shares stand.
    let now: Vec<f64> = (0..5).map(|seat| made[seat] * shares[seat]).collect();
    let again = evened(&now, shares, 0.5);
    for (a, b) in shares.iter().zip(again) {
        assert!((a - b).abs() < 1e-9);
    }
    assert_eq!(
        evened(&made, [1.0; SEATS], 1.0)[2..5],
        [1.0; 3],
        "left alone at one"
    );
}
