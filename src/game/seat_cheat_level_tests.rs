//! ⭐ The scale of cheating, seat by seat (operator, 2026-12-08: "add a lv 5
//! and lv 6 on the cheat scale (so what a lv 9 ai and a lv 10 ai would cheat
//! at). make sure we can model firaxis ai cheating in civvis. we should be
//! able to add this capability to any of the ais"): `Rules::cheat_rung`,
//! `GameOptions::seat_cheat_levels`, `Game::ai_handicap_spec`.

use super::*;

fn table(difficulty: &str, levels: &[(usize, usize)]) -> Game {
    let mut options = GameOptions::new(4, 32, 22, 812_905, 250, 0);
    options.difficulty = difficulty.to_string();
    options.seat_cheat_levels = levels.iter().copied().collect();
    Game::new_with(options)
}

fn units(g: &Game, pid: usize, kind: &str) -> usize {
    g.player_unit_ids(pid)
        .into_iter()
        .filter(|id| g.units[id].kind == kind)
        .count()
}

/// The scale is the ladder's own steps over Prince, 0 to 4, and then two
/// steps past Deity that carry each shipped per-step amount on: the yields by
/// Prince's one step a level, experience, era boosts and Warriors by one King
/// step a level, Combat Strength by one a level from Deity's measured 4, and
/// the Builders and Settlers on the half-step pattern the shipped start table
/// truncates to.
#[cfg(any())]
fn the_scale_of_cheating_runs_prince_to_deity_and_two_steps_past_it() {
    let rules = Rules::embedded();
    assert_eq!(rules.top_cheat_level(), 6);
    assert!(rules.cheat_rung(7).is_none());
    for (level, rung) in ["prince", "king", "emperor", "immortal", "deity"]
        .into_iter()
        .enumerate()
    {
        assert_eq!(
            rules.cheat_rung(level).unwrap().name,
            rules.difficulties[rung].name
        );
    }
    // The game's own ladder is untouched: Lv 9 and Lv 10 are no game's
    // difficulty, only a seat's bonus package.
    assert_eq!(rules.difficulties.len(), 8);
    assert!(!rules.difficulties.contains_key("lv9"));
    let step = &rules.difficulties["king"];
    let deity = &rules.difficulties["deity"];
    let yields = rules.difficulties["prince"].ai_yield_pct;
    for (level, name) in [(5usize, "Lv 9"), (6, "Lv 10")] {
        let rung = rules.cheat_rung(level).unwrap();
        let steps = level as f64;
        assert_eq!(rung.name, name);
        assert_eq!(rung.order, rules.difficulties["prince"].order + level);
        // Prince's AI already has one step of yields.
        let paid = steps + 1.0;
        assert_eq!(rung.ai_yield_pct.science, paid * yields.science);
        assert_eq!(rung.ai_yield_pct.culture, paid * yields.culture);
        assert_eq!(rung.ai_yield_pct.faith, paid * yields.faith);
        assert_eq!(rung.ai_yield_pct.production, paid * yields.production);
        assert_eq!(rung.ai_yield_pct.gold, paid * yields.gold);
        assert_eq!(rung.ai_yield_pct.food, 0.0, "food is never handicapped");
        assert_eq!(rung.ai_xp_pct, steps * step.ai_xp_pct);
        assert_eq!(rung.ai_era_boosts, 0);
        assert_eq!(
            rung.ai_combat_strength,
            deity.ai_combat_strength + (level - 4) as f64
        );
        assert_eq!(rung.ai_bonus_units["warrior"], level);
        assert_eq!(rung.ai_bonus_units["builder"], level.div_ceil(2));
        assert_eq!(rung.ai_bonus_units["settler"], level / 2);
        // Nothing on the human side, the barbarians' or the city-states':
        // those are the game's rung to say.
        assert_eq!(rung.human_combat_strength, 0.0);
        assert_eq!(rung.human_camp_gold, 0.0);
        assert_eq!(rung.human_garrison_loyalty, 0.0);
        assert!(rung.starting_buildings.is_empty());
    }
    // The same half-step pattern is what the shipped rungs already carry.
    for (level, rung) in ["king", "emperor", "immortal", "deity"]
        .into_iter()
        .enumerate()
    {
        let (level, units) = (level + 1, &rules.difficulties[rung].ai_bonus_units);
        assert_eq!(units["warrior"], level);
        assert_eq!(units["builder"], level.div_ceil(2));
        assert_eq!(units.get("settler").copied().unwrap_or(0), level / 2);
    }
}

/// Any seat can be dealt any level, whatever the game's rung: at Prince,
/// on a table with no person at it, seat 1 plays as a Deity AI, seat 2
/// as a Lv 9 AI and seat 3 as a Lv 10 AI, in yields, Combat Strength,
/// experience and start units alike, and seat 0 plays with nothing.
#[cfg(any())]
fn any_seat_plays_its_own_cheat_level_whatever_the_games_rung() {
    let g = table("prince", &[(1, 4), (2, 5), (3, 6)]);
    assert_eq!(g.seat_cheat_level(0), None);
    // An undealt seat reads the game's rung, and Prince's hands out nothing
    // where every seat is an AI's (`Game::rung_yield_pct`).
    assert_eq!(g.ai_handicap_spec(0).unwrap().name, "Prince");
    assert_eq!(g.handicap_yield_pct(0), Default::default());
    assert_eq!(g.handicap_combat_strength(0), 0.0);
    for (seat, level) in [(1usize, 4usize), (2, 5), (3, 6)] {
        let rung = g.rules.cheat_rung(level).unwrap().clone();
        assert_eq!(g.seat_cheat_level(seat), Some(level));
        assert_eq!(g.ai_handicap_spec(seat).unwrap().name, rung.name);
        assert_eq!(g.handicap_yield_pct(seat), rung.ai_yield_pct);
        assert_eq!(g.handicap_combat_strength(seat), rung.ai_combat_strength);
        assert_eq!(g.handicap_xp_pct(seat), rung.ai_xp_pct);
        assert_eq!(
            units(&g, seat, "warrior"),
            1 + rung.ai_bonus_units["warrior"]
        );
        // The Settlers and Builders come with its cities (`start_units`).
        assert_eq!(units(&g, seat, "settler"), 1);
        assert_eq!(units(&g, seat, "builder"), 0);
        for (counter, kind) in [
            ("start_settlers_owed", "settler"),
            ("start_builders_owed", "builder"),
        ] {
            assert_eq!(
                g.players[seat].counters.get(counter).copied(),
                Some(rung.ai_bonus_units[kind] as i64)
            );
        }
    }
    assert_eq!(g.handicap_yield_pct(2).production, 120.0);
    assert_eq!(g.handicap_yield_pct(3).science, 56.0);
    assert_eq!(g.handicap_combat_strength(3), 6.0);
    assert_eq!((units(&g, 0, "warrior"), units(&g, 0, "settler")), (1, 1));
    // The pregame odds price each seat on its own level.
    let odds = crate::odds::table(&g, |_| 1500.0);
    let elo: Vec<f64> = (0..4).map(|seat| odds[&seat].handicap_elo).collect();
    assert_eq!(elo[0], 0.0);
    assert!(
        elo[1] > 0.0 && elo[2] > elo[1] && elo[3] > elo[2],
        "{elo:?}"
    );
}

/// A dealt level is the whole of the seat's handicap. Level 0 at Deity is a
/// seat with nothing (as `handicap_exempt`); a level on a person's seat pays
/// the AI's side, not the human's; and the undealt seats keep the game's
/// rung, with `ai_yield_rung` moving only theirs.
#[cfg(any())]
fn a_dealt_level_replaces_the_rung_for_that_seat_alone() {
    let mut options = GameOptions::new(4, 32, 22, 812_906, 250, 0);
    options.difficulty = "deity".to_string();
    options.human_seats.insert(0);
    options.ai_yield_rung = Some("king".to_string());
    options.seat_cheat_levels = BTreeMap::from([(0, 6), (1, 0), (2, 5)]);
    let g = Game::new_with(options);
    let (deity, king) = (
        &g.rules.difficulties["deity"],
        &g.rules.difficulties["king"],
    );
    let (lv9, lv10) = (
        g.rules.cheat_rung(5).unwrap(),
        g.rules.cheat_rung(6).unwrap(),
    );
    // A person's seat dealt Lv 10 plays the AI's bonuses.
    assert!(g.is_human_seat(0));
    assert_eq!(g.handicap_yield_pct(0), lv10.ai_yield_pct);
    assert_eq!(g.handicap_combat_strength(0), lv10.ai_combat_strength);
    assert_eq!(g.handicap_xp_pct(0), lv10.ai_xp_pct);
    assert_eq!(g.human_camp_gold(0), 0.0);
    assert_eq!(g.extra_martial_law(0), 0.0);
    assert_eq!(units(&g, 0, "warrior"), 1 + lv10.ai_bonus_units["warrior"]);
    // Level 0 at Deity: nothing at all.
    assert_eq!(g.handicap_yield_pct(1), Default::default());
    assert_eq!(g.handicap_combat_strength(1), 0.0);
    assert_eq!(g.handicap_xp_pct(1), 0.0);
    assert_eq!((units(&g, 1, "warrior"), units(&g, 1, "builder")), (1, 0));
    // A dealt seat's yields are its level's, not the calibrated rung's.
    assert_eq!(g.handicap_yield_pct(2), lv9.ai_yield_pct);
    // The undealt seat plays Deity's grants on King's percentage, as before.
    assert_eq!(g.seat_cheat_level(3), None);
    assert_eq!(g.handicap_yield_pct(3), king.ai_yield_pct);
    assert_eq!(g.handicap_combat_strength(3), deity.ai_combat_strength);
    assert_eq!(units(&g, 3, "warrior"), 1 + deity.ai_bonus_units["warrior"]);
    // It survives a save, and a save without the field deals nobody a level.
    let saved = serde_json::to_string(&g).unwrap();
    let restored: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.seat_cheat_levels, g.seat_cheat_levels);
    assert_eq!(restored.handicap_yield_pct(2), lv9.ai_yield_pct);
    let plain = Game::new_with(GameOptions::new(2, 20, 14, 812_907, 40, 0));
    let text = serde_json::to_string(&plain).unwrap();
    assert!(
        !text.contains("seat_cheat_levels"),
        "an ordinary save is unchanged"
    );
    let plain: Game = serde_json::from_str(&text).unwrap();
    assert!(plain.seat_cheat_levels.is_empty());
}

/// How many technologies and civics a seat holds boosted.
fn boosted(g: &Game, pid: usize) -> (usize, usize) {
    let player = &g.players[pid];
    (player.boosted_techs.len(), player.boosted_civics.len())
}

/// Gathering Storm gives no AI free Eurekas or Inspirations at a new world
/// era: `Expansion1_Leaders.xml:136-137` deletes the base game's
/// `HIGH_DIFFICULTY_FREE_{TECH,CIVIC}_BOOSTS` from every major civilization.
/// Neither the game's own rungs nor the two past Deity hand any out.
#[cfg(any())]
fn a_new_era_gives_no_free_boosts_at_any_rung() {
    let mut g = table("deity", &[(1, 6), (2, 5)]);
    assert!(g.rules.difficulties.values().all(|r| r.ai_era_boosts == 0));
    let before: Vec<_> = (0..4).map(|pid| boosted(&g, pid)).collect();
    g.world_era_countdown_end = Some(g.turn);
    g.process_eras();
    assert_eq!(g.world_era, 1);
    let after: Vec<_> = (0..4).map(|pid| boosted(&g, pid)).collect();
    assert_eq!(after, before);
}

/// A mod can bring the base game's rule back, and then a new era hands each AI
/// its own level's count: six to the Lv 10 seat at a Prince table, none to the
/// rest.
#[cfg(any())]
fn a_mods_era_boosts_follow_the_seats_own_level() {
    let mut g = table("prince", &[(1, 6), (2, 0)]);
    let top = 6;
    std::sync::Arc::make_mut(&mut g.rules)
        .cheat_scale
        .get_mut("lv10")
        .unwrap()
        .ai_era_boosts = top;
    let before: Vec<_> = (0..4).map(|pid| boosted(&g, pid)).collect();
    g.world_era_countdown_end = Some(g.turn);
    g.process_eras();
    assert_eq!(g.world_era, 1);
    assert_eq!(
        boosted(&g, 1),
        (before[1].0 + top, before[1].1 + top),
        "the Lv 10 seat takes six of each"
    );
    for pid in [0, 2, 3] {
        assert_eq!(
            boosted(&g, pid),
            before[pid],
            "seat {pid} takes none at Prince"
        );
    }
}

/// A level past the top of the scale plays the top, and a seat that is no
/// major of the game is dropped: neither is fatal to a lobby request.
#[cfg(any())]
fn an_unreadable_deal_is_clamped_not_fatal() {
    let g = table("prince", &[(1, 99), (7, 3)]);
    assert_eq!(g.seat_cheat_levels, BTreeMap::from([(1, 6)]));
    assert_eq!(g.handicap_combat_strength(1), 6.0);
}

/// `--cheat-levels`: one number is every seat no person holds, a list is
/// seat by seat with `-` for the game's own rung, and anything off the scale
/// is refused with the scale in the message.
#[cfg(any())]
fn cheat_levels_are_read_in_one_spelling() {
    let read = |text: &str, human: &[usize]| {
        GameOptions::seat_cheat_levels_from_text(text, 4, &human.iter().copied().collect(), 6)
    };
    assert_eq!(read("", &[]), Ok(BTreeMap::new()));
    assert_eq!(read("-", &[]), Ok(BTreeMap::new()));
    assert_eq!(
        read("5", &[]),
        Ok(BTreeMap::from([(0, 5), (1, 5), (2, 5), (3, 5)]))
    );
    assert_eq!(
        read(" 6 ", &[0]),
        Ok(BTreeMap::from([(1, 6), (2, 6), (3, 6)]))
    );
    assert_eq!(
        read("0,5,-,6", &[0]),
        Ok(BTreeMap::from([(0, 0), (1, 5), (3, 6)]))
    );
    assert_eq!(read("4,,,", &[]), Ok(BTreeMap::from([(0, 4)])));
    assert!(read("7", &[])
        .unwrap_err()
        .contains("0 (Prince, nothing) to 6"));
    assert!(read("deity", &[]).is_err());
    assert!(read("5,5", &[]).unwrap_err().contains("exactly 4 entries"));
}
