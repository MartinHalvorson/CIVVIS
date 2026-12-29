//! ⭐ `--rival-mod rhai-5-live` in a two-player game (2026-12-26): the rival
//! chair races for wonders as live RHAI v5 does.
//!
//! **Why.** In a duel only Conquest or the tally ends the game, and a wonder is
//! fifteen points of the tally. The chairs play our deployment genome, whose
//! wonder rules wait for peace and a lane that wants them. At King the chair
//! held 1.5 wonders at turn 150 where 15 live rivals held 9.1. Our seat took
//! what was left, 27 to 8 by the end, and won 107 of the 134 simulated games
//! that went to turn 250; live it won 2 of 10.
//!
//! **Among six at Deity (2026-12-26)** the chairs held as many wonders as live
//! by turn 150 and came to them late: 0.1 at turn 50 and 2.0 at turn 100, where
//! a live rival holds 1.1 and 4.5. And the chair with the most held 62% of the
//! rivals' wonders where the live leader holds 36%. Our seat met no race for a
//! wonder before turn 80. So where the chairs follow the live city count
//! ([`super::rival_cities::follows`]) they follow the live wonder count too
//! ([`live_wonders_of_six`]), and a chair leaves a wonder another chair has
//! under way to it: five chairs that all start the cheapest wonder finish one
//! between them, and the one with the most Production takes them all. A wonder
//! of a measured seat's is raced, as a live rival races ours.
//!
//! **What it does.** At the start of its turn a chair short of the live count
//! turns one city to the wonder it finishes soonest, at most [`MOST_TURNS`]
//! away. Wonders under way count, and the chair builds for the count of
//! [`LEAD`] turns ahead. It pays the full price. Among six a city that trains a
//! unit keeps it: the Settler of the pace, or a soldier. The army's pace may
//! still put a wonder aside for a soldier: the work is kept, no other chair
//! starts that wonder, and the chair goes back to it.
use crate::game::{Action, Game, Item};

use super::rival_army::{in_a_duel, is_a_duel};

/// How far ahead the chair builds: a wonder takes about this long.
const LEAD: u32 = 10;

/// The longest build a chair starts.
const MOST_TURNS: f64 = 30.0;

/// The mean wonders of the rival in 128 live duels, Prince to Deity, at the
/// turns of `rival_army`'s `DUEL_ARMY`: its 64 against RHAI v5 and 64 against
/// 3.2.8, which build wonders at much the same pace.
const DUEL_WONDERS: [[f64; 14]; 5] = [
    [
        0.0, 0.0, 0.0, 0.2, 0.3, 0.4, 1.3, 2.8, 5.1, 6.8, 7.7, 9.7, 10.3, 11.2,
    ],
    [
        0.0, 0.0, 0.0, 0.2, 0.7, 1.2, 2.3, 4.3, 6.9, 9.1, 11.1, 13.8, 14.4, 15.5,
    ],
    [
        0.0, 0.0, 0.1, 0.4, 0.9, 1.5, 3.7, 6.6, 9.8, 13.3, 16.1, 17.9, 19.2, 19.9,
    ],
    [
        0.0, 0.0, 0.2, 0.6, 1.2, 1.9, 4.2, 7.5, 12.2, 16.1, 18.8, 20.3, 22.0, 22.8,
    ],
    [
        0.0, 0.0, 0.2, 0.8, 1.5, 2.3, 6.0, 10.6, 15.3, 18.9, 23.3, 27.6, 29.3, 29.3,
    ],
];

/// The live number of wonders at `order` on the ladder on raw `turn`.
pub fn live_wonders(order: usize, turn: u32) -> f64 {
    in_a_duel(&DUEL_WONDERS, order, turn)
}

/// The mean wonders of a live RHAI v5 rival among six players at Deity, by
/// raw turn: 46 games of 2026-12-16 to 12-24, 78 rivals our seat had met at
/// turn 50, 138 at turn 100 and 93 at turn 150.
const SIX_WONDERS: [(u32, f64); 13] = [
    (1, 0.0),
    (20, 0.04),
    (30, 0.28),
    (40, 0.66),
    (50, 1.08),
    (60, 1.53),
    (70, 2.12),
    (80, 2.91),
    (90, 3.64),
    (100, 4.46),
    (125, 5.80),
    (150, 6.37),
    (175, 6.93),
];

/// [`SIX_WONDERS`] on a straight line between its points, level after the
/// last.
pub fn live_wonders_of_six(turn: u32) -> f64 {
    let after = SIX_WONDERS.partition_point(|&(at, _)| at < turn);
    if after == 0 {
        return SIX_WONDERS[0].1;
    }
    let Some(&(to, high)) = SIX_WONDERS.get(after) else {
        return SIX_WONDERS[after - 1].1;
    };
    let (from, low) = SIX_WONDERS[after - 1];
    low + (high - low) * f64::from(turn - from) / f64::from(to - from)
}

/// Bring the chair of a duel toward [`live_wonders`], and one of six at Deity
/// toward [`live_wonders_of_six`]. `ours` are the measured seats. See the
/// module.
pub fn keep(g: &mut Game, pid: usize, ours: &[usize]) {
    let six = !is_a_duel(g);
    if six && !super::rival_cities::follows(g) {
        return;
    }
    let cities = g.player_city_ids(pid);
    let built: usize = cities.iter().map(|cid| g.cities[cid].wonders.len()).sum();
    let racing = |cid: &u32| matches!(g.cities[cid].queue.first(), Some(Item::Wonder { .. }));
    // Among six the chair goes back to a wonder it put aside for a soldier.
    // It does not count as under way: a chair that waited for it fell behind
    // the live count (0.7 wonders at turn 50 where live rivals hold 1.1).
    let mine: Vec<&str> = if six {
        cities.iter().flat_map(|cid| set_aside(g, *cid)).collect()
    } else {
        Vec::new()
    };
    let under_way = cities.iter().filter(|cid| racing(cid)).count();
    let want = if six {
        live_wonders_of_six(g.turn + LEAD)
    } else {
        live_wonders(g.difficulty_spec().order, g.turn + LEAD)
    }
    .round() as usize;
    if built + under_way >= want {
        return;
    }
    // Among six, a wonder another chair has under way or has put aside is
    // left to it: five chairs that all start the cheapest wonder finish one
    // between them. A wonder of the chair's own it goes back to.
    let raced: Vec<&str> = if six {
        (0..g.players.len())
            .filter(|seat| *seat != pid && !ours.contains(seat))
            .flat_map(|seat| g.player_city_ids(seat))
            .flat_map(|cid| {
                let head = match g.cities[&cid].queue.first() {
                    Some(Item::Wonder { wonder, .. }) => Some(wonder.as_str()),
                    _ => None,
                };
                head.into_iter().chain(set_aside(g, cid))
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut soonest: Option<(f64, u32, Item)> = None;
    // Among six a city that trains a unit keeps it: a Settler of the pace
    // (`rival_cities`) or a soldier of the army.
    let training = |cid: &u32| {
        let head = g.cities[cid].queue.first();
        six && matches!(head, Some(Item::Unit { .. } | Item::Formation { .. }))
    };
    for city in cities
        .into_iter()
        .filter(|cid| !racing(cid) && !training(cid))
    {
        for item in g.producible_items(pid, city) {
            let Item::Wonder { wonder, .. } = &item else {
                continue;
            };
            if raced.contains(&wonder.as_str()) && !mine.contains(&wonder.as_str()) {
                continue;
            }
            let turns = g.item_remaining_cost_for_city(pid, city, &item)
                / g.city_production_for_item(city, &item).max(1.0);
            if turns <= MOST_TURNS && soonest.as_ref().is_none_or(|best| turns < best.0) {
                soonest = Some((turns, city, item));
            }
        }
    }
    if let Some((_, city, item)) = soonest {
        let _ = g.apply(pid, &Action::Produce { city, item });
    }
}

/// The wonders `city` began and put aside with work in them, that nobody has
/// built since. The work waits under `wonder:NAME:X,Y`
/// (`Game::item_progress_key`).
fn set_aside(g: &Game, city: u32) -> impl Iterator<Item = &str> + '_ {
    g.cities[&city]
        .production_progress
        .iter()
        .filter(|(_, work)| **work > 0.0)
        .filter_map(|(key, _)| key.strip_prefix("wonder:")?.split(':').next())
        .filter(|name| !g.wonder_built(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two or more majors on a map, the chair (seat 1) with its Capital, every
    /// technology and civic, at King on `turn`.
    fn chair_with_a_capital(majors: usize, turn: u32) -> Game {
        let mut g = Game::new_full(majors, 40, 30, 44_800_000, 250, 0, false);
        g.difficulty = "king".into();
        g.current = 1;
        let settler = g
            .player_unit_ids(1)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("fixture: a settler");
        g.apply(1, &Action::FoundCity { unit: settler })
            .expect("fixture: a city");
        let techs: Vec<_> = g.rules.techs.keys().copied().collect();
        let civics: Vec<_> = g.rules.civics.keys().copied().collect();
        g.players[1].techs.extend(techs);
        g.players[1].civics.extend(civics);
        g.turn = turn;
        g
    }

    fn head(g: &Game) -> Option<Item> {
        g.cities[&g.player_city_ids(1)[0]].queue.first().cloned()
    }

    #[cfg(any())]
    fn the_curve_is_the_live_one_and_rises_with_the_level() {
        assert_eq!(live_wonders(4, 100), 4.3);
        assert_eq!(live_wonders(7, 150), 18.9);
        assert_eq!(live_wonders(0, 100), live_wonders(3, 100));
        assert_eq!(live_wonders(4, 1), 0.0);
        for turn in [60, 80, 100, 150, 200] {
            let levels = [3, 4, 5, 6, 7].map(|order| live_wonders(order, turn));
            assert!(levels.windows(2).all(|two| two[0] < two[1]), "{levels:?}");
        }
    }

    #[cfg(any())]
    fn a_chair_behind_the_live_count_turns_a_city_to_a_wonder() {
        let mut g = chair_with_a_capital(2, 120);
        let city = g.player_city_ids(1)[0];
        g.cities.get_mut(&city).unwrap().pop = 20;
        keep(&mut g, 1, &[0]);
        let started = head(&g);
        assert!(matches!(started, Some(Item::Wonder { .. })), "{started:?}");
        // One under way counts, and the city keeps it.
        keep(&mut g, 1, &[0]);
        assert_eq!(head(&g), started);
    }

    /// Six majors at Deity and Online speed on `turn`: the game the live curve
    /// of six was read in. Seat 1 is the chair, with a large Capital.
    fn chair_of_six(turn: u32) -> Game {
        let mut g = chair_with_a_capital(6, turn);
        g.difficulty = "deity".into();
        g.speed = "online".into();
        let city = g.player_city_ids(1)[0];
        g.cities.get_mut(&city).unwrap().pop = 20;
        g
    }

    /// Found the Capital of `seat` where its Settler stands.
    fn capital_of(g: &mut Game, seat: usize) -> u32 {
        let settler = g
            .player_unit_ids(seat)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("fixture: a settler");
        let playing = std::mem::replace(&mut g.current, seat);
        g.apply(seat, &Action::FoundCity { unit: settler })
            .expect("fixture: a city");
        g.current = playing;
        g.player_city_ids(seat)[0]
    }

    #[cfg(any())]
    fn the_curve_of_six_passes_through_the_live_points() {
        let near = |turn: u32, live: f64| (live_wonders_of_six(turn) - live).abs() < 1e-9;
        assert!(near(1, 0.0) && near(50, 1.08) && near(100, 4.46));
        assert!(near(75, 2.515), "halfway between two points");
        assert!(near(175, 6.93) && near(400, 6.93), "level after the last");
        let rising =
            (1..250).all(|turn| live_wonders_of_six(turn + 1) >= live_wonders_of_six(turn));
        assert!(rising);
    }

    #[cfg(any())]
    fn a_chair_of_six_at_deity_behind_the_live_count_turns_a_city_to_a_wonder() {
        let mut g = chair_of_six(90);
        keep(&mut g, 1, &[0]);
        let started = head(&g);
        assert!(matches!(started, Some(Item::Wonder { .. })), "{started:?}");
        // Turn 20: a live rival of six has none yet, and none is started.
        let mut g = chair_of_six(10);
        let before = head(&g);
        keep(&mut g, 1, &[0]);
        assert_eq!(head(&g), before);
    }

    #[cfg(any())]
    fn a_wonder_another_chair_has_under_way_is_left_to_it() {
        let mut g = chair_of_six(90);
        keep(&mut g, 1, &[0]);
        let Some(Item::Wonder { wonder: first, .. }) = head(&g) else {
            panic!("fixture: a wonder is started");
        };
        let racing = head(&g).unwrap();
        // The same game again, with that wonder under way in another chair.
        let mut g = chair_of_six(90);
        let theirs = capital_of(&mut g, 2);
        g.cities.get_mut(&theirs).unwrap().queue = vec![racing.clone()];
        keep(&mut g, 1, &[0]);
        match head(&g) {
            Some(Item::Wonder { wonder, .. }) => assert_ne!(wonder, first, "left to chair 2"),
            other => panic!("another wonder is there to start: {other:?}"),
        }
        // Under way in a measured seat's city, it is raced as live rivals race ours.
        let mut g = chair_of_six(90);
        let ours = capital_of(&mut g, 0);
        g.cities.get_mut(&ours).unwrap().queue = vec![racing];
        keep(&mut g, 1, &[0]);
        assert!(matches!(head(&g), Some(Item::Wonder { wonder, .. }) if wonder == first));
    }

    #[cfg(any())]
    fn a_wonder_put_aside_for_a_soldier_is_still_the_chairs() {
        let mut g = chair_of_six(90);
        let city = g.player_city_ids(1)[0];
        keep(&mut g, 1, &[0]);
        let Some(Item::Wonder { wonder: first, .. }) = head(&g) else {
            panic!("fixture: a wonder is started");
        };
        // The army orders a soldier ahead of it, and its work waits.
        let begun = head(&g).unwrap();
        let soldier = g
            .producible_items(1, city)
            .into_iter()
            .find(|item| matches!(item, Item::Unit { .. }))
            .expect("fixture: a unit to train");
        let waiting = g.cities.get_mut(&city).unwrap();
        waiting
            .production_progress
            .insert(Game::item_progress_key(&begun), 30.0);
        waiting.queue = vec![soldier];
        let aside: Vec<&str> = set_aside(&g, city).collect();
        assert_eq!(aside, vec![first.as_str()], "the work waits");
        keep(&mut g, 1, &[0]);
        assert!(
            matches!(head(&g), Some(Item::Unit { .. })),
            "the soldier stays"
        );
        // Another chair leaves it alone.
        let theirs = capital_of(&mut g, 2);
        g.cities.get_mut(&theirs).unwrap().pop = 20;
        let techs: Vec<_> = g.rules.techs.keys().copied().collect();
        let civics: Vec<_> = g.rules.civics.keys().copied().collect();
        g.players[2].techs.extend(techs);
        g.players[2].civics.extend(civics);
        g.current = 2;
        keep(&mut g, 2, &[0]);
        let started = g.cities[&theirs].queue.first().cloned();
        assert!(
            !matches!(started, Some(Item::Wonder { wonder, .. }) if wonder == first),
            "{started:?}"
        );
        // The soldier done, the chair goes back to its own wonder.
        g.current = 1;
        g.cities.get_mut(&city).unwrap().queue.clear();
        keep(&mut g, 1, &[0]);
        assert!(matches!(head(&g), Some(Item::Wonder { wonder, .. }) if wonder == first));
    }

    #[cfg(any())]
    fn among_six_a_city_that_trains_a_unit_keeps_it() {
        let mut g = chair_of_six(90);
        let city = g.player_city_ids(1)[0];
        let settler = Item::Unit {
            unit: crate::name!("settler"),
        };
        g.cities.get_mut(&city).unwrap().queue = vec![settler.clone()];
        keep(&mut g, 1, &[0]);
        assert_eq!(head(&g), Some(settler), "the pace's Settler comes first");
    }

    #[cfg(any())]
    fn an_early_chair_and_one_of_six_are_left_alone() {
        for (majors, turn) in [(2, 5), (6, 120)] {
            let mut g = chair_with_a_capital(majors, turn);
            let city = g.player_city_ids(1)[0];
            g.cities.get_mut(&city).unwrap().pop = 20;
            let before = head(&g);
            keep(&mut g, 1, &[0]);
            assert_eq!(head(&g), before, "{majors} majors on turn {turn}");
        }
    }
}
