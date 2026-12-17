//! `disrupt-waits-for-the-match-point`: our Spies run Disrupt Rocketry only
//! against a racer on its last space projects; before that they steal, gain
//! sources or listen.
//!
//! ## Why
//!
//! Live Lv 8 Deity and Lv 7 Immortal seats, 11-02 to 11-05 (session -71's
//! census, re-IDs matched: the host re-creates a travelling or escaping Spy
//! under a new unit id, so a removal is a death only when no Spy with its XP
//! reappears): of 102 Disrupt Rocketry orders, 51 Spies died within 8 turns
//! (50%), against 5 of 78 for Gain Sources (6%) and 3 of 44 for Listening
//! Post (7%); and no disruption visibly delayed a winner. In the four science losses traced the winner's third
//! project landed 5-10 turns before its fourth (the Exoplanet expedition):
//! Spain t168 -> t178, Zulu t157 -> t162, Phoenicia t155 -> t164, India's
//! third at t163 before its win at t182. That window, and the laser projects
//! after it, are where a delay can change the result; earlier, a Disrupt
//! spends a Spy with even odds of dying on a race the rival has twenty turns to recover.
//! `disrupt-before-the-sources` sends a level-0 Spy to Disrupt from the
//! racer's first project.
//!
//! ## What the gene does
//!
//! While the owner of the city a Spy stands in has landed fewer than
//! [`MATCH_POINT_STAGES`] space projects, Disrupt Rocketry is withheld from
//! that Spy: dropped from its legal missions in the spy pass, skipped by
//! `science-denial-every-pad`, and not the reason `disrupt-before-the-sources`
//! sends a recruit in. Where it is withheld, `spies-steal-the-lead`'s steal
//! stands aside as well (steals in racers' cities lost 16 of 25 Spies), so
//! the Spy runs the safe operation, Listening Post or Gain Sources, and lives
//! to the match point; steals in other leaders' cities are untouched. From
//! the match point on, every path is the old one.
//! `Kind::OptIn`; off, nothing changes.
//!
//! The native source-preparation routine also has an independent, narrower
//! hold. Mali lost two Spies on three attacks before Persia's Mars Colony:
//! the host offered 15.6% and 37.1% disruption odds, no Gain Sources for
//! these agents, and a sure Listening Post. One early blanket hold would
//! also have erased Ethiopia's 62.5% attempt that pillaged Gaul's pad.
//!
//! Rome met the opposite case in `civvis-t7-20261204T082003Z`: the
//! level-three Isidora could already Disrupt Mbanza Kongo at 73.8% on t145,
//! the same host quote as the real order 12 turns later. Holding until
//! Mars spent those ready turns on Listening Post. Let an experienced Spy
//! use a safe native offer after Moon, only on an ordinarily covered pad.
//! Theodora's recruit in Linköping got a 62.5% offer immediately after a
//! host-confirmed Gain Sources on t170. Waiting instead spent that window
//! on Listening Post. Use this exact preparation's completion turn too,
//! but not the other recruit's unprepared 37.1% offer in Fukuoka on t168.
//! The general recruit stage floor and risky or unprepared missions still wait.
//! Native Ramses, t127 Dundee and t131 Aberdeen: actual Gain Sources had
//! just lifted each quote to 73.8% success and 5.5% loss risk, but both
//! agents listened because Scotland had not landed on the Moon. After the
//! Moon the same stage hold also spent Ramses's 83.6% quotes on listening.
//! A strong exact quote already includes the effects of sources, policy and
//! experience. After Satellite spend it only as real preparation ends, and
//! after Moon spend it even if the agent's displayed rank is still low.

use super::*;

/// A racer with this many space projects landed is at its match point.
pub(crate) const MATCH_POINT_STAGES: usize = 3;
const EARLY_STRONG_QUOTE: f64 = 0.70;
const EARLY_FRESH_SOURCES_QUOTE: f64 = 0.625;

impl AdvancedAi {
    /// The broad stage gate, or the narrow host-quoted preparation fallback.
    pub(super) fn disrupt_held_for_the_match_point(&self, g: &Game, spy: u32) -> bool {
        self.broad_disrupt_hold(g, spy)
    }

    fn broad_disrupt_hold(&self, g: &Game, spy: u32) -> bool {
        self.disrupt_waits_for_the_match_point
            && g.spies
                .get(&spy)
                .and_then(|agent| agent.city)
                .and_then(|city| g.cities.get(&city))
                // `disrupt-from-the-first-landing` moves the match point to the
                // first landed project; see `match_point_stages`.
                .is_some_and(|city| {
                    Self::science_denial_stages(g, city.owner) < self.match_point_stages()
                })
    }

    /// A stronger host-confirmed launch-denial opportunity at a different
    /// rival. Count a mission already ordered this turn too, so the reserve
    /// does not depend on unit IDs or order-loop iteration.
    fn other_racer_has_risky_disruption(g: &Game, spy: u32, pid: usize, rival: usize) -> bool {
        g.spies.values().any(|other| {
            if other.id == spy
                || other.owner != pid
                || other.captured_by.is_some()
                || other.ready_turn > g.turn
                || other.mission.as_ref().is_some_and(|mission| {
                    mission.kind != "disrupt_rocketry" || mission.started != g.turn
                })
            {
                return false;
            }
            let Some(city) = other.city.and_then(|id| g.cities.get(&id)) else {
                return false;
            };
            if city.owner == pid
                || city.owner == rival
                || Self::science_denial_stages(g, city.owner) == 0
            {
                return false;
            }
            let Some((success, fail)) = g
                .host_unit_facts
                .get(&other.id)
                .filter(|facts| {
                    facts.spy_operation.is_none()
                        && facts
                            .spy_missions
                            .as_ref()
                            .is_some_and(|m| m.contains("disrupt_rocketry"))
                })
                .and_then(|facts| facts.spy_targets.as_ref())
                .and_then(|targets| targets.get("disrupt_rocketry"))
                .and_then(|quote| quote.success.zip(quote.fail))
            else {
                return false;
            };
            (0.39..=1.0).contains(&success) && (0.0..=1.0).contains(&fail) && success + fail <= 0.90
        })
    }

    /// Whether the host or the board offers `spy` a Disrupt Rocketry this
    /// gene withholds: the Spy stands in a racer's city before the match
    /// point. `spies-steal-the-lead` stands aside there too.
    pub(super) fn disrupt_withheld_here(&self, g: &Game, spy: u32) -> bool {
        self.disrupt_held_for_the_match_point(g, spy)
            && g.spies.get(&spy).is_some_and(|agent| {
                Self::racer_spy_disrupt_offered(g, spy, &g.legal_spy_actions(agent.owner, spy))
            })
    }

    /// `legal` without Disrupt Rocketry while it is withheld from `spy`.
    pub(super) fn withhold_early_disrupts(
        &self,
        g: &Game,
        spy: u32,
        mut legal: Vec<Action>,
    ) -> Vec<Action> {
        if self.broad_disrupt_hold(g, spy) {
            legal.retain(|action| {
                !matches!(action, Action::SpyMission { mission, .. } if mission == "disrupt_rocketry")
            });
        }
        legal
    }

    /// The racer stages `disrupt-before-the-sources` reads before a recruit
    /// disrupts: its own floor, or the match point under this gene.
    pub(super) fn disrupt_from_stages(&self) -> usize {
        if self.disrupt_waits_for_the_match_point {
            self.match_point_stages()
        } else {
            super::disrupt_before_the_sources::DISRUPT_FROM_STAGES
        }
    }
}

#[cfg(test)]
mod tests;
