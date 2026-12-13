//! `rear-cities-industrialize-through-the-war`: at war with a major, a city
//! away from the front lets the industry claims
//! (`industrial-zone-claims-the-producer-queue`'s Industrial Zone or
//! Workshop, `industrial-zone-claims-the-factory`'s Factory or power plant)
//! take the place of the soldier at the head of its queue when the build is
//! done within [`REAR_INDUSTRY_MAX_TURNS`] turns. While
//! `threatened-war-holds-the-claims` holds the economy's claims, those two
//! claims still run, for the rear cities only.
//!
//! **Why (live Civ 6, 2026-12-11/12: 15 lost and 6 won Domination games, 19
//! won Science games).** A lost Domination seat ended its game out-produced
//! three to one: 240 Production against the best rival's 944 at t200, after
//! 196 against 542 at t150. It did not lack the zones (2.6 Industrial Zones
//! at t150 against 3.3 in the won games) so much as what stands in them: 0.6
//! Factories and 0.5 power plants at t150 against 2.2 and 1.8. Over the
//! city-turns with a standing Industrial Zone and Workshop after
//! Industrialization, 51% had no Factory in the lost games, 22% in the won
//! ones and 27% in the won Science games; 42% of those turns in the lost
//! games trained a soldier. Both claims leave a soldier at the head of its
//! queue whenever we are at war with a major (`capped_aqueduct_may_defer`),
//! and the war hold, on 29% of the lost games' turns from t100 with about
//! half the cities away from the front, stops them in every city. The one
//! Factory claim of civvis-t12-20261212T213548Z (t148, "reaches 8 more of our
//! cities") came on its last turn of peace; civvis-t12-20261212T212120Z's
//! 25-citizen city stood at 83 Production with its zone and no Workshop
//! from t152 to the end, training Machine Guns, Modern AT and a Giant Death
//! Robot.
//!
//! A Factory pays +3 Production to every city centre within six tiles of
//! its zone and +3 more powered, so one Factory reaching three cities repays
//! a ten-turn delay to one soldier in about as many turns, for the rest of
//! a war that in the lost games ran a median 100 turns.
//!
//! **The gene.** A city is rear by
//! `rear-cities-grow-through-the-war-hold`'s test
//! ([`AdvancedAi::rear_cities_under_the_war_hold`]): not the plan's
//! threatened city, not attacked within four turns, and pressed by no
//! visible or remembered hostile. At war with a major, the two claims hand
//! `capped_aqueduct_may_defer` a peace flag for a rear city whose build is
//! done within the bound, so a soldier there defers like any routine item.
//! A wall breaker, a deterrent and an item finishing this turn still keep
//! their queue, and every other rule of both claims (one claim a turn, the
//! Settler, Granary and science exemptions, the claims' own turn caps) is
//! unchanged. Under the war hold (not the outgrown army's, which has no
//! front), the two claims run with their city loops limited to the rear
//! cities. Front cities keep training. Off (the default) nothing here runs.

use super::*;

/// The slowest an industry build may be to take a rear city's queue from
/// its soldier at war. Both claims' own cap
/// ([`crate::ai::industrial_zones::PRODUCER_ZONE_MAX_TURNS`], 20 turns) still
/// applies at peace.
pub(crate) const REAR_INDUSTRY_MAX_TURNS: f64 = 10.0;

impl AdvancedAi {
    /// The cities of `pid` where this turn's industry claims may displace a
    /// soldier: at war with a major, the rear cities. Empty with the gene off
    /// or at peace.
    pub(super) fn rear_industry_cities(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        at_major_war: bool,
    ) -> BTreeSet<u32> {
        if !self.rear_cities_industrialize_through_the_war || !at_major_war {
            return BTreeSet::new();
        }
        self.rear_cities_under_the_war_hold(g, pid, plan)
    }

    /// The war flag an industry claim hands `capped_aqueduct_may_defer` for
    /// the head of `cid`, whose build would take `turns`: peace for a rear
    /// city whose build is done within [`REAR_INDUSTRY_MAX_TURNS`], so its
    /// soldier defers; `at_major_war` otherwise. `rear` is empty with the gene
    /// off, which leaves the flag as it was.
    pub(super) fn rear_industry_war_flag(
        rear: &BTreeSet<u32>,
        cid: u32,
        turns: f64,
        at_major_war: bool,
    ) -> bool {
        at_major_war && !(rear.contains(&cid) && turns <= REAR_INDUSTRY_MAX_TURNS)
    }

    /// Whether an industry claim may consider `cid` in this pass: always,
    /// unless the war hold has opened the claims to the rear cities only and
    /// `cid` is not one of them.
    pub(super) fn rear_industry_open(&self, cid: u32) -> bool {
        self.rear_industry_open_under_the_hold
            .as_ref()
            .is_none_or(|rear| rear.contains(&cid))
    }

    /// Opens the industry claims to the rear cities for this idle-queue pass,
    /// when the war holds the claims and the gene is on. Returns whether any
    /// rear city is open; otherwise it leaves the set empty and returns
    /// false, and the hold keeps both claims shut as it does today.
    pub(super) fn open_rear_industry_under_the_war_hold(
        &mut self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        self.rear_industry_open_under_the_hold = None;
        if !self.rear_cities_industrialize_through_the_war {
            return false;
        }
        let rear = self.rear_cities_under_the_war_hold(g, pid, plan);
        if rear.is_empty() {
            return false;
        }
        think!(self.journal(), Cities, Detail,
               "Rear cities keep their industry through the war hold";
               "rear-cities-industrialize-through-the-war: {} of {} cities are away from \
                the front; the Industrial Zone, Workshop, Factory and power plant claims \
                stay open there",
               rear.len(), g.player_city_ids(pid).len());
        self.rear_industry_open_under_the_hold = Some(rear);
        true
    }

    /// Ends the pass [`Self::open_rear_industry_under_the_war_hold`] opened.
    pub(super) fn close_rear_industry_under_the_war_hold(&mut self) {
        self.rear_industry_open_under_the_hold = None;
    }

    /// The journal's note for an industry claim this gene let through: under
    /// the war hold, or over a soldier at war. Empty otherwise, and always
    /// with the gene off.
    pub(super) fn rear_industry_note(
        &self,
        g: &Game,
        head: Option<&Item>,
        at_major_war: bool,
    ) -> &'static str {
        if !self.rear_cities_industrialize_through_the_war {
            return "";
        }
        if self.rear_industry_open_under_the_hold.is_some() {
            return "; rear-cities-industrialize-through-the-war: a rear city under the war hold";
        }
        let soldier = matches!(head, Some(Item::Unit { unit })
            if g.rules.units.get(unit).is_some_and(|spec| spec.class == "military"));
        if at_major_war && soldier {
            "; rear-cities-industrialize-through-the-war: a rear city at war, ahead of its soldier"
        } else {
            ""
        }
    }
}

#[cfg(test)]
mod tests;
