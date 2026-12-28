//! `science-campus-and-library-pass-the-claims`: on a Science seat a city's
//! first Campus and then its Library go ahead of the economy claims that keep
//! its queue, by the rules `campus-and-library-before-the-claims` already
//! plays for a Domination or Score seat, but never ahead of a soldier.
//!
//! **Why (live Deity, 6-player Continents, Online, the 38 Science-lane games
//! of 2026-11-23..28 with full event logs).** The science seat's Science is
//! half the best rival's at every mark, and the largest piece of it that the
//! seat controls is when its Campuses stand: Campuses 2 to 4 finished at
//! t35/53/60/70/84 in the fastest third of games (Rocketry by t121-135,
//! Science 124 at t100) and at t43/78/97/98/104 in the slowest third (Science
//! 63 at t100), with the cities founded on the same turns in both. Across the
//! 297 cities founded after the capital by t100 (267 finished a Campus in
//! game), founding to a finished Campus took a median 35 turns (29 in the
//! fast third, 43 in the slow), and it split into:
//!
//! | piece of the wait (mean turns, share) | all | fast third | slow third |
//! |---|---|---|---|
//! | Writing not yet known | 1.6 (4%) | 1.7 (5%) | 1.7 (3%) |
//! | no slot, or no legal tile | 2.2 (5%) | 2.2 (7%) | 1.6 (3%) |
//! | Campus on the host's menu, something else chosen | 28.5 (66%) | 18.6 (57%) | 34.7 (69%) |
//! | placed, building | 8.0 (19%) | 8.0 (24%) | 8.7 (17%) |
//! | placed, interrupted | 2.8 (6%) | 2.3 (7%) | 3.6 (7%) |
//!
//! While the Campus was on the menu and not placed the cities built soldiers
//! (22% of those city-turns), Monuments and Granaries (20%), other districts
//! (13%: Aqueducts, Commercial Hubs, Diplomatic Quarters, Government Plazas,
//! Harbors, Industrial Zones), Settlers (12%), Builders (12%), other
//! buildings (9%) and Walls (6%). The host locks a district's cost when it is
//! placed (a placed Campus kept its 41 while unplaced ones elsewhere rose to
//! 48 and 73), and the Campuses were placed at a median 1.26 times their
//! price on the first turn they were legal.
//!
//! **What held them (`campus-claims-the-free-slot`'s own journal, replayed).**
//! 945 captured boards of the 26 games that played the pre-cut list (every
//! second turn t20-t120 with a legal, unplaced Campus in a city founded after
//! the capital; 1,954 city-boards) were replayed through `civvis_orders` with
//! each game's own forced genes. The claim took the Campus on 11. It wrote a
//! hold on 844: the early Settler floor 207, the bound Granary claim 173, a
//! head it may not defer 141 (Walls 44, a Builder 40, a Granary 13, a
//! Monument 11, a Diplomatic Quarter 10, a Government Plaza 6), the backlog
//! Builder claim 83, near-rival deterrence 70, an item finishing that turn
//! 54, the capped city's Aqueduct 35, the producer Industrial Zone 28, the
//! idle route's Trader 26, a soldier at war 15 and a wall-breaker 12. On 1,099
//! it wrote nothing: a Campus over its fifteen-turn budget (699), a city of
//! one citizen (241) and other gates (159). The Campuses held by the Granary
//! and Builder claims were a median 11 turns away, those held by the Settler
//! floor 9.
//!
//! `campus-and-library-before-the-claims`, which lets a first Campus and a
//! Library pass exactly those economy heads, was in the forced list of all 26
//! games and passed nothing: it reads [`AdvancedAi::conquest_or_score_seat`].
//! On Domination seats it moved non-capital cities founded by t45 from 36
//! turns (founding to Campus) to 14.5 and the Library from none by t85 to
//! t34, with Science 72.7 at t100 against 56.8 once a retune made the Campus
//! wait behind Builders again (that gene's module note).
//!
//! Replayed with this gene on 20 such boards of 14 of those games (14 where
//! the free-slot claim held a first Campus behind a Granary or Builder, 6 where
//! a standing Campus had no Library) it put a first Campus, a Library or a
//! University first on 13; 4 control boards at t20 did not change
//! (`docs/gene_screens/fires/science-campus-and-library-pass-the-claims.action-pairs.json`).
//!
//! **The gene.** While the active victory target is Science, every rule of
//! `campus_and_library_before_the_claims.rs` plays for the seat
//! ([`AdvancedAi::campus_and_library_seat`]): the first Campus that
//! `campus-claims-the-free-slot` (or `-2`) would claim but for a hold goes
//! ahead of a Builder (the backlog claims' included), a Granary, an
//! Aqueduct, an Industrial Zone, a Commercial Hub or its Market and a Holy
//! Site or Shrine with nothing paid outside the Prophet race's site city; a
//! standing Campus's Library takes the head the same way, in every such
//! city each turn; a first Campus passes a Settler with at most half its cost
//! paid from six cities (founded plus walking), the Library from four. The
//! claimed item then holds its queue against the Granary, backlog Builder,
//! deterrent and siege writers and the governor's rescoring
//! ([`AdvancedAi::campus_and_library_holds`]). A University the Domination
//! rule would put first (within ten Online turns) passes those heads too.
//!
//! **What keeps its queue.** Every soldier, at peace or at war: the near-rival deterrent,
//! a routine unit and a siege reservation's gun all stay first, and Walls,
//! the capital's garrison and archers and the surprise-defence writers run
//! after the claims as before. So do a threatened or freshly attacked city,
//! a front city while a major is at war with us, a Settler below the city
//! count or more than half paid, a Trader, a wonder, a project, saved work
//! within two turns of done under `near-done-work-finishes`, and anything
//! finishing this turn. The first Campus keeps the free-slot claim's
//! fifteen-turn budget and its population floor. The displaced item keeps
//! its progress. Off, nothing changes; on a Domination or Score seat the
//! Domination gene plays exactly as before.
//!
//! Grep the journal for `campus-and-library-before-the-claims:` (the lines
//! the shared rules write).
//!
//! **2026-12-22: off the live list.** Whole games say the wait was worth
//! having. One Science seat against five computer rivals at Deity, 120 paired
//! maps: the live list won 20 with this gene and 28 without it (score +95,
//! z 4.4); added alone to the published defaults it took wins from 29 to 16
//! (z -4.3). Science is 28% up at turn 60, but the seat has 0.8 fewer cities
//! and 5 fewer citizens at turn 100, and by then its Science is behind. A
//! version that never passes a Settler, a Builder, a Granary or an Aqueduct
//! lost as much, so the cost is the early Campus and Library in every city,
//! not what they pass.
//!
//! **2026-12-25: against RHAI as well.** 800 paired Deity maps against five
//! `rhai-5-live` rivals, 120 turns: without the gene 65.5% are alive at turn
//! 100 and with it 65.4%, cities lost are level at 1.96, and Production at
//! turn 100 is 54.7 without it and 50.1 with it (z 4.1). An earlier 130 maps
//! at a higher war rate had lost 0.7 more cities a game without it. On 512
//! maps without early wars the seat won 41.4% without it and 37.7% with it
//! (z 1.6). See #8587.

use super::*;

impl AdvancedAi {
    /// Whether either gene that plays `campus-and-library-before-the-claims`'s
    /// rules is on: that gene or this one. The rules' writers and holds read
    /// this; the seat test is [`Self::campus_and_library_seat`].
    pub(super) fn campus_and_library_armed(&self) -> bool {
        self.science_campus_and_library_pass_the_claims
    }

    /// Whether the rules apply on this seat: a Science seat with the gene on.
    pub(super) fn campus_and_library_seat(&self, g: &Game) -> bool {
        self.science_campus_and_library_pass_the_claims
            && self.active_victory_target(g) == Some(VictoryTarget::Science)
    }
}

#[cfg(test)]
mod tests;
