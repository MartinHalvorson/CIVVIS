//! `monument-first`, the opening's half: the capital's Monument is its second
//! build, straight after the opening's first (the Scout).
//!
//! Operator, playtesting 2026-12-12: "we probably want our top AI strategies
//! scaling culture faster than they do. The easiest fix is to build a
//! monument sooner, in the capital or the 2nd city. A monument can be a good
//! first build for a new city too", and "not first for the capital though.
//! Scout is better there".
//!
//! **Why (38 finished six-player live games, 2026-12-11/12, Prince to
//! Deity, read from each run's `state` events).**
//! - Every capital opened on a Scout, out at turn 4. Its Monument was
//!   started at a median turn 26 and stood at turn 30 (quartiles 25 / 30 /
//!   34; 26 / 32 / 41 at Deity and Immortal), behind the Settlers, the
//!   Builder, the Slingers and Archers.
//! - Until then the empire's Culture is the Palace and its citizens: a
//!   median 1.6 a turn at turns 6-10, 2.5 at turn 20, 5.2 at turn 30, with
//!   one civic at turn 10, two at turn 20 and three at turn 30. The rivals
//!   we had met made a median 12 a turn at turn 30 (17 at Deity and
//!   Immortal), 22 at turn 45 and 37 at turn 60 against our 8 and 12.
//! - The Monument was affordable all along: the capital made 5 Production
//!   at turn 4 and the host quoted the Monument at 5-6 turns there.
//! - The book never reaches its own Monument. The live book is Scout,
//!   Settler, Builder, Monument; the population-two Settler genes
//!   (`capital-settler-after-completion`, `rapid-city-expansion-2`) take
//!   every empty capital queue "while preserving the rest of the opening
//!   book", and `second-city-closes-the-book` closes it at the second city
//!   (turn 18) with the Monument's slot unplayed.
//!
//! **What it does.** With `monument-first` on and the book past its first
//! slot, the capital's first empty queue goes to its Monument, ahead of the
//! population-two Settler genes and the book's next slot, when the Monument
//! finishes within [`OPENING_MONUMENT_MAX_STANDARD`] standard turns. It
//! spends no book slot: the book plays on after it, and a Monument an
//! emergency took the queue from is asked for again at the next empty queue.
//! A capital at war with a major, with a hostile soldier in sight within
//! [`OPENING_MONUMENT_HOSTILE_RADIUS`] tiles, or mustering an ancient rush
//! keeps the book's own order; so does everything that runs before the
//! empty-queue step (the barbarian defence, the owed Scout, the held
//! Settler).
//!
//! The strategic layer's half, a new city opening on its Monument, is
//! `ai/advanced/monument_first.rs`.
use super::BasicAi;
use crate::game::{Action, Game};
use crate::think;

/// The longest the capital's opening Monument may take, in standard turns.
pub(crate) const OPENING_MONUMENT_MAX_STANDARD: u32 = 20;

/// A hostile soldier seen this close to the capital keeps the book's own
/// order (the radius of `scout-first-opening`'s veto).
pub(crate) const OPENING_MONUMENT_HOSTILE_RADIUS: i32 = 5;

impl BasicAi {
    /// `monument-first`: the capital `cid`, idle after the opening's first
    /// build, starts its Monument. True when it did. No-op with the gene
    /// off, before the book's first slot is played and once the book is
    /// closed.
    pub(crate) fn play_monument_after_the_first_build(
        &mut self,
        g: &mut Game,
        pid: usize,
        cid: u32,
    ) -> bool {
        if !self.monument_first
            || self.minor
            || self.barb
            || self.book_pos == 0
            || self.opening_book_played()
        {
            return false;
        }
        // Experiment: levels 0 and 3 leave the capital alone, and level 4
        // lets its first Settler out before the Monument.
        let settled = || {
            g.players[pid]
                .counters
                .get("trained:settler")
                .is_some_and(|trained| *trained > 0)
        };
        match g.seat_cheat_level(pid) {
            Some(0 | 3) => return false,
            Some(4) if !settled() => return false,
            _ => {}
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if !city.is_capital || city.owner != pid || !city.queue.is_empty() {
            return false;
        }
        let home = city.pos;
        let at_major_war = g.at_war_with_a_major(pid);
        let hostile_in_sight = g.units.values().any(|unit| {
            unit.owner != pid
                && g.is_at_war(pid, unit.owner)
                && g.players[pid].turn_visible.contains(&unit.pos)
                && g.wdist(home, unit.pos) <= OPENING_MONUMENT_HOSTILE_RADIUS
                && g.rules.units[&unit.kind].class == "military"
        });
        if at_major_war || hostile_in_sight {
            return false;
        }
        let Some(monument) = Self::civ_building(g, pid, cid, "monument") else {
            return false;
        };
        let turns = g.host_production_turns(cid, &monument).unwrap_or_else(|| {
            let remaining = g.item_cost_for_city(pid, cid, &monument)
                - g.item_invested_production(cid, &monument);
            remaining.max(0.0) / g.city_yields(cid).production.max(0.5)
        });
        if turns > g.standard_duration(OPENING_MONUMENT_MAX_STANDARD) as f64
            || g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: monument,
                },
            )
            .is_err()
        {
            return false;
        }
        think!(self.journal, Cities, Decision,
               "{} follows its first build with its Monument", g.cities[&cid].name;
               "monument-first: the opening's first build is out and the Monument takes \
                {turns:.1} turns; the Settler and the rest of the opening book follow it");
        true
    }
}

#[cfg(test)]
mod tests;
