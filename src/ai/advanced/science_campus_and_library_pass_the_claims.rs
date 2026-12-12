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
//! `campus-and-library-before-the-claims` plays for the seat as it does for a
//! Domination seat ([`AdvancedAi::campus_and_library_seat_reach`]), with its
//! reach capped at [`ScienceFirstReach::Economy`]: the first Campus that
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
//! rule would put first (within ten Online turns) passes those heads too,
//! and `science-universities-pass-the-claims`'s own passes stay open beside
//! it.
//!
//! **One quick Builder.** On the t64 board of `civvis-t11-20261212T012206Z`,
//! Angkor Wat answered eleven unimproved worked tiles and no charges. Its
//! Library passed the Builder and the Ancestral Hall passed the Library.
//! The Plaza already yields to a backlog Builder if it can still see it.
//! With two Builders' worth of work and less than one in reserve, keep the
//! last quick Builder ahead of an unstarted Library or Eureka build. A first Campus still
//! takes its slot. A paid Library and the other cities keep their claims.
//!
//! **What keeps its queue.** Every soldier, at peace or at war: the reach is
//! never [`ScienceFirstReach::EconomyAndArmy`], so the near-rival deterrent,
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

use super::campus_and_library_before_the_claims::ScienceFirstReach;
use super::*;

impl AdvancedAi {
    /// Count a Builder at this city's head separately from other queues and
    /// field units. Keep the ordinary time limit even for a large backlog.
    pub(super) fn science_keeps_scarce_builder(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        head: &Item,
        proposed: &Item,
    ) -> bool {
        if !matches!(head, Item::Unit { unit } if *unit == "builder")
            || !self.science_campus_and_library_pass_the_claims
            || !self.base.builders_cover_the_worked_backlog
            || !self.base.the_worked_backlog_gets_its_builder_first
            || !self.backlog_builder_takes_the_queue
            || self.active_victory_target(g) != Some(VictoryTarget::Science)
            || g.item_invested_production(cid, proposed) > 0.0
        {
            return false;
        }
        let _memo = g.query_memo();
        let charges = g.builder_charges(pid).max(1);
        let other = BasicAi::builder_charge_cover(g, pid) - charges;
        if other >= charges || BasicAi::unimproved_worked_tiles(g, pid) < 2 * charges as usize {
            return false;
        }
        self.backlog_builder_holds(g, pid, cid, plan, head)
            && self.production_build_turns(g, pid, cid, head)
                <= g.standard_duration(BasicAi::WORKED_BACKLOG_BUILDER_MAX_TURNS) as f64
    }

    /// Whether either gene that plays `campus-and-library-before-the-claims`'s
    /// rules is on: that gene or this one. The rules' writers and holds read
    /// this; the seat test is [`Self::campus_and_library_seat_reach`].
    pub(super) fn campus_and_library_armed(&self) -> bool {
        self.campus_and_library_before_the_claims || self.science_campus_and_library_pass_the_claims
    }

    /// The farthest the rules reach on this seat: a soldier too on a
    /// Domination or Score seat with `campus-and-library-before-the-claims`,
    /// the economy's heads only on a Science seat with this gene, `None`
    /// otherwise.
    pub(super) fn campus_and_library_seat_reach(&self, g: &Game) -> Option<ScienceFirstReach> {
        if self.campus_and_library_before_the_claims && self.conquest_or_score_seat(g) {
            return Some(ScienceFirstReach::EconomyAndArmy);
        }
        (self.science_campus_and_library_pass_the_claims
            && self.active_victory_target(g) == Some(VictoryTarget::Science))
        .then_some(ScienceFirstReach::Economy)
    }
}

#[cfg(test)]
mod tests;
