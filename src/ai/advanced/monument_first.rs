//! `monument-first`, the strategic layer's half: a city of ours with no
//! Monument takes its idle queue for one, and the routine claims leave it
//! there until it stands.
//!
//! Operator, playtesting 2026-12-12: "a monument can be a good first build
//! for a new city too". The opening's half (the capital's Monument straight
//! after its Scout) is `ai/monument_opens_the_city.rs`.
//!
//! **Why (38 finished six-player live games, 2026-12-11/12, Prince to
//! Deity, read from each run's `state` events; 143 cities founded by turn
//! 60 besides the capital).**
//! - The Monument was the city's first build in 29 of the 143 and its
//!   second in 22; in 70 it was the seventh item or later, or not started
//!   by turn 120. The other first builds were a Builder (20), an Archer
//!   (19), Walls (18), a Scout (17), a Warrior (10) and a Granary (9).
//! - A second city waited a median 57 turns from its founding for its
//!   Monument (quartiles 34 / 57 / 76), a later city 38. The empire held a
//!   median of one Monument in five cities at turn 60, and made 12 Culture
//!   a turn there against a median 37 for the rivals it had met (51 at
//!   Deity and Immortal).
//! - Starting it first was not enough. The claims that follow took the
//!   queue back: 19 of the 29 cities that started on their Monument still
//!   stood it 30 turns or more after they were founded. One second city
//!   started its Monument the turn after it was founded (turn 20) and
//!   finished it at turn 91, another started at turn 19 and finished at 76.
//! - It was affordable from the start: the host quoted the Monument at a
//!   median 12 turns in a city just founded (quartiles 9 / 12 / 17), inside
//!   the 14-turn cap of the capital's claim in 71% of them.
//! - Culture is also what grows a city's borders; a city just founded makes
//!   about a third of one Culture a turn without a Monument.
//!
//! **What it does.** With `monument-first` on, a city of ours other than the
//! capital that has no Monument and can finish one within
//! [`MONUMENT_MAX_STANDARD`] standard turns takes an idle queue for
//! it, straight after the floor's Settler, the backlog's first Builder and
//! the capital's own Monument claim, and ahead of the Granary, the deterrent,
//! the Trader and the Campus claims. It displaces nothing: a working queue
//! finishes its head first.
//!
//! While that Monument is the head and the city still wants it
//! ([`AdvancedAi::opening_monument_holds`]), the floor's Settler, the bound
//! Granary, the idle-route Trader, the backlog Builder, the free-slot Campus
//! and the governor's rescoring leave it there. The deterrent, every Walls
//! claim, the missing land eye and the defence writers do not read the hold
//! and take the queue as before; the Monument keeps its progress and is
//! asked for again at the next idle queue.
//!
//! A threatened city, one attacked within four turns, one with an at-war
//! major's soldier within `MONUMENT_THREAT_RADIUS` tiles or a barbarian
//! raider in its home ring makes no claim and holds none. The claim stands
//! aside with the capital's under the war's and the outgrown army's holds
//! (`run_idle_queue_claims`). The capital is not claimed here: its Monument
//! is the opening book's (`ai/monument_opens_the_city.rs`).
//!
//! Off, nothing runs.

use super::culture_monuments::MONUMENT_MAX_STANDARD;
use super::*;

impl AdvancedAi {
    /// The Monument `cid` opens on and its build turns: the gene on, a city
    /// of ours other than the capital with none built, no threat, buildable
    /// in time. `None` otherwise and with the gene off.
    pub(super) fn opening_monument_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<(Item, f64)> {
        // Experiment: levels 0 and 2 leave the new cities alone.
        if !self.monument_first || matches!(g.seat_cheat_level(pid), Some(0 | 2)) {
            return None;
        }
        // Experiment: level 4 takes the capital here too, once it has
        // trained its first Settler.
        let after_the_settler = g.seat_cheat_level(pid) == Some(4)
            && g.players[pid]
                .counters
                .get("trained:settler")
                .is_some_and(|trained| *trained > 0);
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || (city.is_capital && !after_the_settler)
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || Self::monument_city_under_arms(g, pid, city.pos)
            || Self::early_settler_raider_near(g, city.pos)
        {
            return None;
        }
        let monument = BasicAi::civ_building(g, pid, cid, "monument")?;
        let turns = g.host_production_turns(cid, &monument).unwrap_or_else(|| {
            let remaining = g.item_cost_for_city(pid, cid, &monument)
                - g.item_invested_production(cid, &monument);
            remaining.max(0.0) / g.city_yields(cid).production.max(0.5)
        });
        (turns <= g.standard_duration(MONUMENT_MAX_STANDARD) as f64).then_some((monument, turns))
    }

    /// Whether `item` at the head of `cid` is the Monument this gene opens
    /// the city on and the city still wants it: the floor's Settler, the
    /// bound Granary, the idle-route Trader, the backlog Builder, the
    /// free-slot Campus and the governor's rescoring leave it alone. Always
    /// false with the gene off.
    pub(super) fn opening_monument_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.monument_first {
            return false;
        }
        // Most heads are no Monument: answer those before the city's reach.
        let monument_family = match item {
            Item::Building { building } => {
                *building == "monument"
                    || g.rules
                        .buildings
                        .get(building)
                        .is_some_and(|spec| spec.replaces == Some(crate::name!("monument")))
            }
            _ => false,
        };
        monument_family
            && self
                .opening_monument_item(g, pid, cid, plan)
                .is_some_and(|(monument, _)| monument == *item)
    }

    /// The live hint's half of the opening's Monument. Inside the opening
    /// book the main path plays the capital's queue from `BasicAi::cities`,
    /// which the hint never runs, so the hint asks here: the Monument when
    /// the capital `cid`, idle on `board`, takes it after its first build
    /// (`BasicAi::play_monument_after_the_first_build`). `None` with the gene
    /// off, before the first build, past the book, for any other city, on a
    /// filled queue and for a city the war can reach.
    pub(super) fn hint_opening_monument(
        &mut self,
        board: &mut Game,
        pid: usize,
        cid: u32,
        in_reach_of_war: bool,
    ) -> Option<Item> {
        if in_reach_of_war
            || !self
                .base
                .play_monument_after_the_first_build(board, pid, cid)
        {
            return None;
        }
        board.cities.get(&cid)?.queue.first().cloned()
    }

    /// See the module: every idle city of ours with no Monument starts one.
    /// Exact no-op with the gene off.
    pub(super) fn claim_opening_monuments(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.monument_first {
            return;
        }
        for cid in g.player_city_ids(pid) {
            if !g.cities[&cid].queue.is_empty() {
                continue;
            }
            let Some((monument, turns)) = self.opening_monument_item(g, pid, cid, plan) else {
                continue;
            };
            let name = g.cities[&cid].name.clone();
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: monument,
                },
            )
            .is_ok()
            {
                think!(self.journal(), Cities, Decision,
                       "{name} opens on its Monument";
                       "monument-first: no Monument stands in the city and its queue is idle; \
                        {turns:.1} turns, and the routine claims wait for it");
            }
        }
    }
}

#[cfg(test)]
mod tests;
