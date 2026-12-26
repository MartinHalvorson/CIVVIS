//! ⭐ `--rival-mod rhai-5-live` in a two-player game (2026-12-26): the rival
//! chair races for wonders as live RHAI v5 does.
//!
//! **Why.** In a duel only Conquest or the tally ends the game, and a wonder is
//! fifteen points of the tally. The chairs play our deployment genome, whose
//! wonder rules wait for peace and a lane that wants them. At King the chair
//! held 1.5 wonders at turn 150 where 15 live rivals held 9.1. Our seat took
//! what was left, 27 to 8 by the end, and won 107 of the 134 simulated games
//! that went to turn 250; live it won 2 of 10. With six players the chairs hold
//! as many as live, so nothing changes there.
//!
//! **What it does.** At the start of its turn a chair short of [`live_wonders`]
//! turns one city to the wonder it finishes soonest, at most [`MOST_TURNS`]
//! away. Wonders under way count, and the chair builds for the count of
//! [`LEAD`] turns ahead. It pays the full price.
use crate::game::{Action, Game, Item};

use super::rival_army::{in_a_duel, is_a_duel};

/// How far ahead the chair builds: a wonder takes about this long.
const LEAD: u32 = 10;

/// The longest build a chair starts.
const MOST_TURNS: f64 = 30.0;

/// The mean wonders of the rival in the live duels of `rival_army`'s
/// `DUEL_ARMY`, Prince to Deity, at the same turns.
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

/// Bring the chair of a duel toward [`live_wonders`]. See the module.
pub fn keep(g: &mut Game, pid: usize) {
    if !is_a_duel(g) {
        return;
    }
    let cities = g.player_city_ids(pid);
    let built: usize = cities.iter().map(|cid| g.cities[cid].wonders.len()).sum();
    let racing = |cid: &u32| matches!(g.cities[cid].queue.first(), Some(Item::Wonder { .. }));
    let under_way = cities.iter().filter(|cid| racing(cid)).count();
    let want = live_wonders(g.difficulty_spec().order, g.turn + LEAD).round() as usize;
    if built + under_way >= want {
        return;
    }
    let mut soonest: Option<(f64, u32, Item)> = None;
    for city in cities.into_iter().filter(|cid| !racing(cid)) {
        for item in g.producible_items(pid, city) {
            if !matches!(item, Item::Wonder { .. }) {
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
