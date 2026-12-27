//! `statue-road-takes-celestial-navigation`: with the Diplomatic victory on,
//! a coastal seat that will reach for the Statue of Liberty takes Celestial
//! Navigation (the Harbor) by turn 60 Online, so the Statue's Harbor, its
//! Civil Engineering and the Statue itself can follow.
//!
//! **Why (live T11 Deity, Online, Small Continents, 6 majors, Diplomatic
//! victory on; 17 games of 2026-12-04/05).** The Statue of Liberty is four
//! of the twenty Diplomatic Victory points, no rival built it in any of the
//! 17 games, and the seat held it in four of the six wins. The road to it is
//! a chain: the Statue stands on a coast beside a Harbor, so
//! `diplo-seat-statue-harbor-2` claims that Harbor first (from turn 120 for a
//! Science, Culture or Religion seat), and `racer-seat-statue-civic-first`
//! takes Civil Engineering only once a Harbor with the Statue's room stands
//! or is queued. The Harbor needs Celestial Navigation, a 120-cost Classical
//! technology. The six seats that built the Statue knew it at t53-65,
//! adopted Mercantilism at t105-125 and Civil Engineering at t120-132. Five
//! losses ended on 11-19 points with it late or never:
//! civvis-t11-20261205T171031Z (Religion, t155, lost on 19),
//! civvis-t11-20261205T120625Z (Religion, t104; Civil Engineering t158, the
//! Statue 26 turns in production at its t184 loss on 19),
//! civvis-t11-20261205T160518Z (Science, t147, lost on 17),
//! civvis-t11-20261205T003134Z (Religion, t97; Civil Engineering t157, lost on
//! 16) and civvis-t11-20261205T174658Z (never, lost on 11). Three of them
//! journal no Statue line at all: no Harbor could be claimed, so no Civil
//! Engineering was chased. Every Religion seat of the 17 knew the technology
//! late (t80-155).
//!
//! **What the gene does**, for a seat in a game with the Diplomatic victory
//! on whose empire touches the coast, from [`STATUE_ROAD_FROM_STANDARD`]
//! standard turns (turn 60 Online), while the Statue is still open and
//! Celestial Navigation is not known, and only for a seat that will reach for
//! the Statue (`diplo-seat-statue-harbor-2` on, and a Diplomacy seat, a Science
//! seat under `science-seat-builds-the-statue` or a Culture or Religion seat
//! under `culture-and-religion-build-the-statue`): Celestial Navigation and
//! each technology on the way to it (Sailing, Astrology) are worth
//! [`STATUE_ROAD_VALUE`] more in the research score. Nothing else changes;
//! the Harbor, the civic and the Statue stay with their own genes. Off, with
//! the Diplomatic victory off, inland, or once the Statue stands anywhere,
//! nothing changes.
//!
//! **Replayed** on 20 research choices of four of those games (each the
//! turn's first state frame, from turn 60 to the live Celestial Navigation):
//! the pick changes on 3, all to Celestial Navigation. 120625Z takes it at
//! t80 (off: Education) and t97 (off: Cartography), where it learned it at
//! t104; 003134Z at t80 (off: Buttress), where it learned it at t97. The
//! other 17 stand: a pick to modernize an army at war (171031Z t65,
//! 160518Z t67-71), or a seat with no coastal city yet (171031Z's cities
//! were all inland until after t113), where the Statue has no site anyway.

use super::*;

/// Standard turns before the credit: turn 60 Online, which the six Statue
/// seats had all passed with Celestial Navigation in hand (t53-65).
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn STATUE_ROAD_FROM_STANDARD() -> u32 { crate::ai::knobs::u(1672, 90) }

/// What the credit adds to each step: the Cartography credit's size
/// (`religion_seat_charts_the_rivals::CARTOGRAPHY_VALUE`), which outranks
/// the ordinary research scores. The steps cost 50 to 120.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn STATUE_ROAD_VALUE() -> f64 { crate::ai::knobs::f(1673, 300.0) }

impl AdvancedAi {
    /// Whether this seat will reach for the Statue: the Statue's Harbor claim
    /// is on, and the seat is a Diplomacy seat or its own target's Statue
    /// gene is on. No turn gate here; see [`Self::statue_road_research_value`].
    fn statue_road_seat(&self, g: &Game) -> bool {
        // `diplo-seat-statue-harbor-2` makes every racing lane a Statue seat
        // (the research value already asks for Diplomatic Victory). No turn
        // gate here either.
        let every_lane = self.diplo_seat_statue_harbor_2;
        self.statue_harbor_on()
            && match self.active_victory_target(g) {
                Some(VictoryTarget::Diplomacy) => true,
                Some(VictoryTarget::Science) => self.science_seat_builds_the_statue || every_lane,
                Some(VictoryTarget::Culture | VictoryTarget::Religion) => {
                    self.culture_and_religion_build_the_statue || every_lane
                }
                _ => false,
            }
    }

    /// What the gene adds to `tech` in the research score: zero, or
    /// [`STATUE_ROAD_VALUE`] for Celestial Navigation or a step toward it.
    /// See the module.
    pub(super) fn statue_road_research_value(&self, g: &Game, pid: usize, tech: &str) -> f64 {
        if !self.statue_road_takes_celestial_navigation
            || !g.victory_conditions.diplomatic
            || g.turn < g.standard_duration(STATUE_ROAD_FROM_STANDARD())
            || !self.statue_road_seat(g)
            || g.players[pid]
                .techs
                .contains(&crate::name!("celestial_navigation"))
            || !self.tech_leads_to(g, tech, "celestial_navigation")
            || !BasicAi::empire_is_coastal(g, pid)
            || !Self::statue_still_open(g)
        {
            return 0.0;
        }
        STATUE_ROAD_VALUE()
    }
}

#[cfg(test)]
mod tests;
