//! `diplo-seat-statue-harbor-2`: in a game with Diplomatic Victory on, a
//! Science, Culture or Religious seat takes the Statue of Liberty's road from
//! turn 135 standard (90 Online). That road is the Harbor claim, Civil
//! Engineering as the civic goal and the Statue claim. Version one of
//! `diplo-seat-statue-harbor` (the Harbor for a Diplomacy seat) is kept
//! whole.
//!
//! **Why (live Deity, 7 days to 2026-12-11, 6-player Continents, Online).**
//! Of 66 finished Lv 8 games with Diplomatic Victory on, we won 35, all
//! Diplomatic. No seat won by Science in those games: the lane wins only by
//! handing over to Diplomacy (`diplomatic-lead-takes-the-lane`). The
//! Statue's four points close those games:
//!
//! - We built the Statue in 21 of the 35 wins. In 17 of the 21 it landed on
//!   the turn the game was won.
//! - 19 games were lost to a rival's Science victory. We finished the Statue
//!   in only 3 of them, each one turn before the loss. We reached Civil
//!   Engineering in 12 of the 19; in 7 we never did.
//!
//! The Statue needs a Harbor beside its coast tile (`wonders.json`:
//! `adjacent_district: harbor`). Civil Engineering is pulled forward only
//! once a Harbor that leaves the Statue a site stands or is queued
//! (`diplo-seat-statue-civic-first`, armed). Neither Harbor claim is armed
//! live: `diplo-seat-statue-harbor`, and `science-seat-builds-the-statue`
//! for a Science seat. So a Harbor comes only by chance. In the wins the
//! first one stood at a median of t91 and Civil Engineering at a median of
//! t132. The last three losses (2026-12-11) had none in time:
//!
//! | game | first Harbor | Civil Engineering | points at the loss (ours v best) |
//! |---|---|---|---|
//! | `civvis-t11-20261211T050856Z` | t165 | never (Mercantilism t152) | 18 v 13, t179 |
//! | `civvis-t11-20261211T053931Z` | t169 | never | 17 v 16, t184 |
//! | `civvis-t11-20261211T060828Z` | never | never | 18 v 15, t193 |
//!
//! With no Harbor, the civic slot ran Diplomatic Service, The Enlightenment
//! and Nationalism ahead of Mercantilism. After Mercantilism it took
//! Colonialism, Natural History, Conservation and Cultural Heritage. 050856Z
//! held Mercantilism for 27 turns and never took Civil Engineering, which
//! is the one civic standing between it and four points on 18.
//!
//! **What the gene does.** While Diplomatic Victory is on, the Statue still
//! stands open and the turn is at least [`EVERY_LANE_STATUE_FROM_STANDARD`]
//! (scaled to the game's speed), a Science, Culture or Religious seat is a
//! Statue seat (`statue_harbor_seat`):
//!
//! - the Harbor claim runs for it (`claim_statue_harbor`: the unthreatened
//!   coastal city with the most Production, if it can build the Harbor
//!   within 15 turns on a site that leaves the Statue room);
//! - once a tier-two government civic is in hand and the Harbor stands or is
//!   queued, Civil Engineering is its civic goal (`diplo_statue_civic_goal`,
//!   the `racer-seat-statue-civic-first` branch);
//! - `diplo-seat-wonder-claim` (armed) claims the Statue itself for it, and
//!   only the Statue, the claim's rule for a non-Diplomacy seat;
//! - the armed `statue-road-takes-celestial-navigation` credit reads it
//!   (that gene does nothing live today: it needs a Harbor gene on);
//! - for every Statue seat, Diplomacy included, the Harbor claim runs ahead of
//!   the district claims that can take a city's last free slot (the
//!   Industrial Zone, the free-slot Campus, the Commercial Hub, and the
//!   Culture and Score slot claims; `run_idle_queue_claims`). A queued
//!   district holds its slot, so those claims then pass the city by.
//!
//! **Why the order matters (replay of 050856Z, 2026-12-11).** `civvis_orders
//! --mirror … --resumed` with this gene forced on claims Wente Mapu's Harbor
//! (10 turns, one free slot) at t114 and t115, behind its University. The
//! University finished at t115, and the host's production prompt was
//! answered by the live hint (`hint-runs-the-claims`), which re-runs the
//! claim chain on an emptied queue. There the Industrial Zone claim, earlier
//! in the chain, took the slot first: the hint was an Industrial Zone with
//! the gene on or off, and the slot went to a Commercial Hub at t117. With
//! the Harbor claim placed ahead, the slot is the Harbor's.
//!
//! **The live hint (same replay).** A city whose item finishes gets its next
//! one from the deferred production hint (`preview_live_production`). Live,
//! `hint-runs-the-claims` is off, so the hint runs only the governors and no
//! claim at all: at t115 it answered Wente Mapu with an Industrial Zone,
//! whatever the claim chain wanted. As the Religion founder's Faith claim
//! does, version two puts the Statue's Harbor claim on the hint's board
//! itself (`claim_statue_harbor_for_the_hint`) when the chain does not run.
//!
//! A Diplomacy seat is served at any turn, as under version one. With
//! Diplomatic Victory off, the Statue's points count for nothing, and
//! version two adds nothing. The seat's assigned lane and every other
//! queue rule stand.

use super::*;

/// Standard turns before a Science, Culture or Religious seat reaches for the
/// Statue: 90 on Online. The wins' first Harbor stood at a median of t91
/// Online, and a Harbor takes up to 15 turns
/// ([`STATUE_HARBOR_MAX_TURNS`](super::diplo_statue_harbor::STATUE_HARBOR_MAX_TURNS))
/// before the civic goal opens.
pub(super) const EVERY_LANE_STATUE_FROM_STANDARD: u32 = 135;

impl AdvancedAi {
    /// Whether either version of `diplo-seat-statue-harbor` is on: the
    /// Harbor claim and the Statue road run.
    pub(super) fn statue_harbor_on(&self) -> bool {
        self.diplo_seat_statue_harbor || self.diplo_seat_statue_harbor_2
    }

    /// `diplo-seat-statue-harbor-2`: whether a Science, Culture or Religious
    /// seat reaches for the Statue this turn. False with the gene off, with
    /// Diplomatic Victory off, before
    /// [`EVERY_LANE_STATUE_FROM_STANDARD`], and for any other target.
    pub(super) fn every_lane_reaches_for_the_statue(&self, g: &Game) -> bool {
        self.diplo_seat_statue_harbor_2
            && g.victory_conditions.diplomatic
            && g.turn >= g.standard_duration(EVERY_LANE_STATUE_FROM_STANDARD)
            && matches!(
                self.active_victory_target(g),
                Some(VictoryTarget::Science | VictoryTarget::Culture | VictoryTarget::Religion)
            )
    }
}

impl AdvancedAi {
    /// The Statue's Harbor claim on the live production hint's throwaway
    /// board, for a hint that runs without the claim chain
    /// (`hint-runs-the-claims` off, as live). Under the same holds as the
    /// chain's Statue claims (`statue_claims_run`). Exact no-op with the gene
    /// off. See the module.
    pub(super) fn claim_statue_harbor_for_the_hint(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.diplo_seat_statue_harbor_2 {
            return;
        }
        let war_holds = self.threatened_war_holds_the_claims_holds(g, pid, plan);
        let outgrown = !war_holds && self.outgrown_army_holds_the_claims_holds(g, pid);
        if self.statue_claims_run(g, war_holds || outgrown, outgrown) {
            self.claim_statue_harbor(g, pid, plan);
        } else {
            // `statue-harbor-claim-behind-the-front`: the rear cities under
            // the threatened war's hold. Exact no-op with the gene off.
            self.claim_statue_harbor_behind_the_front(g, pid, plan, war_holds);
        }
    }
}

#[cfg(test)]
mod tests;
