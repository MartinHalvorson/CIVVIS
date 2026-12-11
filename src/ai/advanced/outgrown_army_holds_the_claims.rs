//! `outgrown-army-holds-the-claims`: when the buildup reading of
//! `near-rival-deterrence-holds-late-2` sees a near neighbour at peace
//! outgrowing our army, the seat answers it. Until now nothing did.
//! While that buildup latch holds for a met major at peace with a city within
//! `DETERRENCE_NEAR_TILES` of ours, and our power is below
//! [`LATE_DETERRENCE_RATIO`] of its power (the "alarm"):
//!
//! 1. **The claims stand aside.** The economy's idle-queue claims (Granary,
//!    Trader, backlog Builder, Campus and its buildings, Commercial Hub,
//!    Monuments, Aqueduct, ...) skip this production pass, exactly as under
//!    `threatened-war-holds-the-claims`, so idle queues reach the routine
//!    scorer and the deterrent. The Settler floor, the holdable-land Settler,
//!    Walls and the defensive writers still run.
//! 2. **Their holds stop sparing a city from the deterrent.** In
//!    `deterrence_spares_the_city`, the claim holds (Granary, Aqueduct,
//!    Neighbourhood, Industrial Zone, Factory, Campus building, Campus and
//!    Library, the Domination Monument, the Culture build, the first Seowon)
//!    no longer keep a city's queue. A threatened city, the early Settler
//!    floor, Walls, wonders, invested districts and a nearly built item
//!    still do.
//! 3. **The deterrent reaches the seat.** The opening deterrent opens with
//!    the alarm before its live turn 30 window. Past the window, the
//!    buildup-only late deterrent (and its Gold upgrades and Walls) runs on a
//!    Domination seat too. Version 1 of the late gene (on any standing gap)
//!    still leaves a Domination seat alone.
//! 4. **More units at once.** Up to half our cities (at least
//!    `DETERRENCE_MAX_QUEUED`) may train the deterrent together.
//!
//! The gene turns on the buildup reading itself, so it does not depend on
//! `near-rival-deterrence-holds-late-2` being on. With version 1 of the late
//! gene on, the late claim answers every gap as before and only steps 1, 2
//! and 4 apply (the buildup latch is still read for the alarm).
//!
//! **Why (tourney, 10 of the last 40 reviewed games on 2026-12-05, mistake
//! `army-far-below-deity-neighbor-before-war`).** These games came after
//! `near-rival-deterrence-holds-late-2` was armed (2026-12-05T00:19Z). Its
//! journal line ran in all eight games checked, and in six of them it read
//! the buildup before the neighbour declared. Nothing acted on it:
//!
//! - civvis-t11-20261205T102836Z (Deity duel, Domination): "Phoenicia is
//!   outgrowing our army" at t25 (175 -> 237 against 49 -> 59) and t48
//!   (376 -> 452 against 96 -> 102). `near-rival-deterrence` never fired,
//!   and Campus, Library, Granary and Commercial Hub claims held the
//!   queues. Phoenicia declared at t79 at 109 against 989. No city was taken
//!   all game, and Phoenicia won by conquest.
//! - civvis-t11-20261205T083800Z (Deity duel, Domination): the buildup was
//!   read at t36 (228 -> 305 against 82 -> 83). Granary, Campus, Library and
//!   Monument claims went "ahead of a routine archer / warrior / horseman".
//!   The first deterrent came at t71. Maya declared at t80 at 262 against
//!   457 and won by conquest at t85.
//! - civvis-t11-20261205T061726Z (t46 read, Khmer declared t52, conquest
//!   t124), civvis-t11-20261205T105221Z (t58 read, Zulu declared t60),
//!   civvis-t11-20261205T110703Z (t21 read, before the window, China declared
//!   t27), civvis-t11-20261205T110849Z (Russia declared t115, Győr and Pest
//!   fell t118-t122).
//!
//! Seven of the eight were Domination seats, and
//! `near-rival-deterrence-holds-late` never runs on a Domination seat past
//! the window ("whose army has its own plan"). That plan holds the grand
//! strategy at "expansion" through the first half. In
//! civvis-t11-20261205T110849Z our power fell from 349 at t81 to 147 at t106
//! at peace, then Russia declared.
//!
//! Off: nothing changes. Grep the journal for `outgrown-army-holds-the-claims:`.

use super::near_rival_deterrence::DETERRENCE_MAX_QUEUED;
use super::near_rival_deterrence_holds_late::LATE_DETERRENCE_RATIO;
use super::near_rival_deterrence_holds_late_2::BUILDUP_LATCH_STANDARD;
use super::*;

impl AdvancedAi {
    /// Whether a buildup latch is held for any rival this turn: the cheap
    /// gate the deterrent's phase reads. False with the gene off.
    pub(super) fn outgrown_latch_held(&self, g: &Game) -> bool {
        // `outgrown-army-holds-the-claims-2` carries this version.
        if !self.outgrown_army_on() {
            return false;
        }
        let latch = g.standard_duration(BUILDUP_LATCH_STANDARD).max(1);
        self.deterrence_buildup_latch
            .values()
            .any(|seen| *seen <= g.turn && g.turn - *seen < latch)
    }

    /// The alarm: the strongest met major at peace, with a city within
    /// `DETERRENCE_NEAR_TILES` of ours, whose buildup latch holds while our
    /// power is below [`LATE_DETERRENCE_RATIO`] of its own: (rival, its
    /// power, ours). `None` with the gene off.
    pub(super) fn outgrown_army_alarm(&self, g: &Game, pid: usize) -> Option<(usize, f64, f64)> {
        if !self.outgrown_latch_held(g) {
            return None;
        }
        let latch = g.standard_duration(BUILDUP_LATCH_STANDARD).max(1);
        let ours = g.military_power(pid);
        let homes: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if homes.is_empty() {
            return None;
        }
        self.deterrence_buildup_latch
            .iter()
            .filter(|(_, seen)| **seen <= g.turn && g.turn - **seen < latch)
            .map(|(rival, _)| *rival)
            .filter(|rival| {
                g.players.get(*rival).is_some_and(|other| {
                    other.id != pid
                        && other.alive
                        && !other.is_minor
                        && !other.is_barbarian
                        && !other.is_free_city
                        && g.has_met(pid, other.id)
                        && !g.is_at_war(pid, other.id)
                        && !self.deterrence_spares_a_friend(g, pid, other.id)
                })
            })
            .map(|rival| (rival, g.military_power(rival)))
            .filter(|(rival, theirs)| {
                ours < LATE_DETERRENCE_RATIO * theirs
                    && (Self::deterrence_city_near(g, &homes, *rival)
                        // `outgrown-army-holds-the-claims-2`: a neighbour
                        // whose cities we cannot see within ten tiles. See
                        // `advanced/outgrown_army_holds_the_claims_2.rs`.
                        || self
                            .outgrown_hidden_neighbour(g, pid, &homes, *rival)
                            .is_some())
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            .map(|(rival, theirs)| (rival, theirs, ours))
    }

    /// Step 1 of the module: whether the economy's idle-queue claims stand
    /// aside this pass. False with the gene off or no alarm.
    pub(super) fn outgrown_army_holds_the_claims_holds(&self, g: &Game, pid: usize) -> bool {
        let Some((rival, theirs, ours)) = self.outgrown_army_alarm(g, pid) else {
            return false;
        };
        // `outgrown-army-holds-the-claims-2`: say so when only version 2's
        // wider neighbour test let the alarm through.
        let homes: Vec<Pos> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| g.cities[&cid].pos)
            .collect();
        if let Some(why) = self.outgrown_hidden_neighbour(g, pid, &homes, rival) {
            think!(self.journal(), Cities, Detail,
                "{} is outgrowing our army out of sight: the economy's claims stand aside", g.players[rival].civ;
                "outgrown-army-holds-the-claims-2: {ours:.0} power against their {theirs:.0}, \
                 with their buildup read; {}",
                Self::outgrown_hidden_reason(g, why));
            return true;
        }
        think!(self.journal(), Cities, Detail,
            "{} is outgrowing our army: the economy's claims stand aside", g.players[rival].civ;
            "outgrown-army-holds-the-claims: {ours:.0} power against their {theirs:.0}, below \
             {LATE_DETERRENCE_RATIO:.1} of theirs, with their buildup read; idle queues go to \
             the deterrent and the routine scorer, not to Granaries, Campuses or Monuments");
        true
    }

    /// Step 2 of the module: whether the claims' holds no longer spare a
    /// city from the deterrent. False with the gene off or no alarm.
    pub(super) fn outgrown_army_overrides_the_holds(&self, g: &Game, pid: usize) -> bool {
        self.outgrown_army_alarm(g, pid).is_some()
    }

    /// Step 4 of the module: land units the deterrent may hold in training
    /// at once over `cities` cities.
    pub(super) fn deterrence_max_queued(&self, g: &Game, pid: usize, cities: usize) -> usize {
        if self.outgrown_army_overrides_the_holds(g, pid) {
            cities.div_ceil(2).max(DETERRENCE_MAX_QUEUED)
        } else {
            DETERRENCE_MAX_QUEUED
        }
    }
}

#[cfg(test)]
mod tests;
