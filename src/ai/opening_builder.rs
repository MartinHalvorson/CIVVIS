//! `opening-builder-after-the-first-settler`: the capital's first Builder
//! follows its first Settler.
//!
//! Live Immortal seats, 2026-10-30 (54 games): the capital opened Scout,
//! Settler, slinger, Settler, and the first Builder came at a median turn 26.
//! At turn 40 5% of our owned land stood improved against the rivals' 26%
//! (farms 2% against 15%), and their population ran 1.6x ours from turn 20.
//! The rung hands every rival chair a free Settler and one or two Builders
//! (`Eras.xml`, `AiOnly` rows), so the gap opens before turn 10. The empire's
//! Builder steps size to unimproved WORKED tiles behind a due Settler, which
//! a two-city opening never satisfies.
//!
//! **A Builder one turn from done finishes before the Settler**
//! (`builder_finishes_before_the_settler`, copied from `AdvancedAi`'s
//! `gold-buys-the-opening-builder`, so a person's game only). Owner's hot
//! seat game `p5-pericles-20261204T0221Z`, seat p2 (Macedon, Online speed,
//! 2026-12-03): Pella trained a Builder from turn 6 as the filler under the
//! opening book's held Settler and had 23 of its 25 Production in at turn 9,
//! when the city reached population two and the held Settler took the queue
//! ("the builder resumes afterwards with its progress banked"). Nothing
//! resumes it: the book's Builder slot was already spent, and
//! `rapid-city-expansion-2` gave the next two empty queues (turns 14 and 17)
//! to Settlers. At turn 23 the Builder still stood banked at 23 of 25, no
//! tile of a capital making 7 Production was improved, and the seat held one
//! city. Finishing it cost 2 Production, less than a third of one turn.
//!
//! With the flag on, the held Settler waits one turn while the Builder at
//! the head of the capital's queue finishes this turn
//! ([`BasicAi::builder_holds_the_queue_from_the_settler`]), and a Builder
//! banked that close takes an empty capital queue ahead of the held Settler
//! and of the Settler `rapid-city-expansion-2` reserves
//! ([`BasicAi::resume_nearly_done_builder`]). Both are one turn at most: the
//! Builder leaves the queue when the turn ends.
use super::BasicAi;
use crate::game::{Action, Game, Item};
use crate::think;

impl BasicAi {
    /// Queue the opening Builder in `cid` when it is due; true when it was
    /// queued. `active_settlers` counts Settlers on the board, `builders`
    /// those held and queued.
    pub(super) fn play_opening_builder(
        &mut self,
        g: &mut Game,
        pid: usize,
        cid: u32,
        n_cities: usize,
        active_settlers: usize,
        builders: usize,
    ) -> bool {
        if !self.opening_builder_after_the_first_settler
            || self.opening_builder_paid
            || builders > 0
            || (n_cities < 2 && active_settlers == 0)
            || !self.opening_builder_due(g, pid, cid)
        {
            return false;
        }
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: builder,
            },
        )
        .is_err()
        {
            return false;
        }
        self.opening_builder_paid = true;
        think!(self.journal, Cities, Decision,
               "{} trains the opening Builder", g.cities[&cid].name;
               "opening-builder-after-the-first-settler: the first Settler is out \
                ({n_cities} cities, {active_settlers} walking) and the empire has never held \
                a Builder; it comes ahead of the next Settler");
        true
    }

    /// Whether `cid` is our capital, at peace with every major, free of a
    /// barbarian answer or a siege, with land left to improve and a Builder
    /// it can train.
    fn opening_builder_due(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let city = &g.cities[&cid];
        if self.minor || self.barb || !city.is_capital || city.owner != pid {
            return false;
        }
        let at_major_war = g.players.iter().any(|player| {
            player.id != pid
                && player.alive
                && !player.is_barbarian
                && !player.is_minor
                && g.is_at_war(pid, player.id)
        });
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        !at_major_war
            && self.besieged_city_item(g, pid, cid).is_none()
            && self.barbarian_defense_item(g, pid, cid).is_none()
            && Self::has_builder_work(g, pid)
            && g.can_produce(pid, cid, &builder)
    }

    /// Whether `progress` Production toward a Builder in `cid` leaves no more
    /// than this turn's Production to pay.
    fn builder_finishes_this_turn(g: &Game, pid: usize, cid: u32, progress: f64) -> bool {
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        let rate = g.city_yields(cid).production;
        rate > 0.0 && g.item_cost_for_city(pid, cid, &builder) - progress <= rate + 1e-9
    }

    /// The held opening-book Settler's question before it takes the
    /// capital's queue: true when a Builder at the head finishes this turn,
    /// or when one banked that close has just taken the empty queue
    /// ([`Self::resume_nearly_done_builder`]). The hold then stays pending
    /// and plays next turn. Always false with
    /// `builder_finishes_before_the_settler` off.
    pub(super) fn builder_holds_the_queue_from_the_settler(
        &mut self,
        g: &mut Game,
        pid: usize,
        capital: u32,
    ) -> bool {
        if !self.builder_finishes_before_the_settler {
            return false;
        }
        let city = &g.cities[&capital];
        let heads = matches!(city.queue.first(), Some(Item::Unit { unit }) if *unit == "builder");
        if heads && Self::builder_finishes_this_turn(g, pid, capital, city.production) {
            think!(self.journal, Cities, Decision,
                   "{} finishes its Builder before the opening book's Settler", city.name;
                   "gold-buys-the-opening-builder: {:.0} of the Builder's Production is in \
                    and the city pays the rest this turn; the held Settler takes the queue \
                    next turn",
                   city.production);
            return true;
        }
        self.resume_nearly_done_builder(g, pid, capital)
    }

    /// Put a Builder banked within one turn of done at the head of `cid`'s
    /// empty queue; true when it was queued. The capital only, under the
    /// conditions of the opening Builder (`opening_builder_due`: peace with
    /// every major, no siege, no barbarian answer owed, land left to
    /// improve). One try: a Builder still banked the turn after was not
    /// taken by the host and is left alone until the bank is seen empty
    /// (`banked_builder_resumed`). Always false with
    /// `builder_finishes_before_the_settler` off.
    pub(super) fn resume_nearly_done_builder(
        &mut self,
        g: &mut Game,
        pid: usize,
        cid: u32,
    ) -> bool {
        if !self.builder_finishes_before_the_settler {
            return false;
        }
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if !city.queue.is_empty() {
            return false;
        }
        // A live host's board is rebuilt each turn and keeps a paused
        // Builder's work in `host_saved_work` (the build menu's own row), not
        // in the city's bank; the engine's own games keep it in the bank.
        let key = Game::item_progress_key(&builder);
        let banked = if g.host_observed.is_empty() {
            city.production_progress.get(&key).copied()
        } else {
            g.host_saved_work
                .get(&cid)
                .and_then(|bank| bank.get(&key))
                .copied()
        }
        .unwrap_or(0.0);
        if banked <= 0.0 {
            self.banked_builder_resumed = None;
            return false;
        }
        // One try. The resumed Builder is done when the turn ends, so one
        // still banked on a later turn was not taken by the host, and asking
        // every turn would hold the Settler behind it for good.
        if self
            .banked_builder_resumed
            .is_some_and(|turn| g.turn > turn)
        {
            return false;
        }
        // An empty queue's `production` is overflow the next item starts with.
        if !Self::builder_finishes_this_turn(g, pid, cid, banked + city.production)
            || !self.opening_builder_due(g, pid, cid)
        {
            return false;
        }
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: builder,
            },
        )
        .is_err()
        {
            return false;
        }
        self.banked_builder_resumed = Some(g.turn);
        think!(self.journal, Cities, Decision,
               "{} finishes its banked Builder before the next Settler", g.cities[&cid].name;
               "gold-buys-the-opening-builder: {banked:.0} of the Builder's Production was \
                already paid and the city pays the rest this turn");
        true
    }
}

#[cfg(test)]
mod tests;
