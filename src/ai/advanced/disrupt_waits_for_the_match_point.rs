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
    fn native_pre_mars_denial_profile(&self, g: &Game) -> bool {
        self.disrupt_waits_for_the_sources
            && self.seen_pad_starts_the_denial
            && !g.host_observed.is_empty()
            && !g.is_arena()
            && g.difficulty == "deity"
            && g.game_speed == crate::setup::GameSpeed::Online
            && g.map_script == crate::setup::MapScript::Continents
            && g.victory_conditions.science
    }

    /// A planned Gain Sources is not evidence of preparation. Remember only
    /// an operation the host reported in progress on this agent and city.
    /// The first ready turn is the only extra pre-Mars opening it can grant.
    pub(super) fn remember_host_spy_preparations(&mut self, g: &Game, pid: usize) {
        if pid != crate::game::MIRRORED_SEAT
            || !self.disrupt_waits_for_the_match_point
            || !self.native_pre_mars_denial_profile(g)
        {
            return;
        }
        self.host_spy_preparations.retain(|spy, (city, ends)| {
            *ends >= g.turn
                && g.spies.get(spy).is_some_and(|agent| {
                    agent.owner == pid && agent.captured_by.is_none() && agent.city == Some(*city)
                })
                && g.host_unit_facts.get(spy).is_some_and(|facts| {
                    facts
                        .spy_operation
                        .as_deref()
                        .is_none_or(|op| op == "gain_sources")
                })
        });
        for (&spy, agent) in &g.spies {
            if agent.owner != pid || agent.captured_by.is_some() {
                continue;
            }
            if let Some((city, ends)) = agent.city.zip(
                g.host_unit_facts
                    .get(&spy)
                    .filter(|facts| facts.spy_operation.as_deref() == Some("gain_sources"))
                    .and_then(|facts| facts.spy_operation_ends)
                    .filter(|ends| *ends > g.turn),
            ) {
                self.host_spy_preparations.insert(spy, (city, ends));
            }
        }
    }

    /// The broad stage gate, or the narrow host-quoted preparation fallback.
    pub(super) fn disrupt_held_for_the_match_point(&self, g: &Game, spy: u32) -> bool {
        self.broad_disrupt_hold(g, spy) || self.native_long_shot_waits_for_mars(g, spy)
    }

    fn broad_disrupt_hold(&self, g: &Game, spy: u32) -> bool {
        self.disrupt_waits_for_the_match_point
            && !self.native_prepared_spy_can_open_before_mars(g, spy)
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

    /// Before Mars, a ready agent may act on a pad the ordinary denial
    /// planner already covers. An actual host quote, not an inferred success
    /// rate or hidden city production, lets that Spy use the early window.
    fn native_prepared_spy_can_open_before_mars(&self, g: &Game, spy: u32) -> bool {
        if !self.native_pre_mars_denial_profile(g) {
            return false;
        }
        let Some(agent) = g.spies.get(&spy) else {
            return false;
        };
        if agent.owner != crate::game::MIRRORED_SEAT
            || agent.captured_by.is_some()
            || agent.ready_turn > g.turn
            || agent.mission.is_some()
        {
            return false;
        }
        let Some(city) = agent.city.and_then(|id| g.cities.get(&id)) else {
            return false;
        };
        let racer = &g.players[city.owner];
        if racer.science_projects.contains("launch_mars_colony")
            || racer.science_projects.contains("exoplanet_expedition")
        {
            return false;
        }
        let fresh = self.host_spy_preparations.get(&spy) == Some(&(city.id, g.turn));
        let floor = if racer.science_projects.contains("launch_moon_landing") {
            if fresh {
                EARLY_FRESH_SOURCES_QUOTE
            } else {
                EARLY_STRONG_QUOTE
            }
        } else if fresh && racer.science_projects.contains("launch_earth_satellite") {
            EARLY_STRONG_QUOTE
        } else {
            return false;
        };
        let Some(targets) = g
            .host_unit_facts
            .get(&spy)
            .filter(|facts| facts.spy_operation.is_none())
            .and_then(|facts| facts.spy_targets.as_ref())
        else {
            return false;
        };
        let Some(quote) = targets.get("disrupt_rocketry") else {
            return false;
        };
        let Some((success, fail)) = quote.success.zip(quote.fail) else {
            return false;
        };
        (floor..=1.0).contains(&success)
            && (0.0..=1.0).contains(&fail)
            && (0.90..=1.0 + f64::EPSILON).contains(&(success + fail))
            && !targets
                .get("gain_sources")
                .and_then(|q| q.success)
                .is_some_and(|odds| (0.999..=1.0).contains(&odds))
            && city.districts.iter().any(|(district, pos)| {
                *pos == quote.pos
                    && g.district_family(*district) == "spaceport"
                    && g.map.get(*pos).is_some_and(|tile| !tile.pillaged)
            })
            && crate::mirror::modeled_major_player_count(g) == 6
            && self
                .seen_pad_racers(g, agent.owner)
                .iter()
                .any(|target| target.racer == city.owner && target.pads.contains(&city.id))
    }

    /// Native preparation has run out. Leave the agent on a sure mission
    /// only when the actual quote shows a long shot and high loss risk.
    /// In Deity France, Rustavi's 37.1% mission (after Gain Sources) killed
    /// the agent before Georgia reached Moon or Mars. It had landed an
    /// Earth Satellite and offered a safe Listening Post. The same turn
    /// Canada offered the second agent a stronger but still risky mission.
    /// Reserve the weaker agent when both would otherwise be exposed.
    /// An unopposed first-Satellite offer, Mars, preparation, and unknown
    /// odds keep the ordinary decision.
    fn native_long_shot_waits_for_mars(&self, g: &Game, spy: u32) -> bool {
        if !self.disrupt_waits_for_the_sources
            || g.is_arena()
            || g.host_observed.is_empty()
            || g.difficulty != "deity"
            || g.game_speed != crate::setup::GameSpeed::Online
            || g.map_script != crate::setup::MapScript::Continents
            || !g.victory_conditions.science
        {
            return false;
        }
        let Some(agent) = g.spies.get(&spy) else {
            return false;
        };
        let Some(city) = agent.city.and_then(|id| g.cities.get(&id)) else {
            return false;
        };
        let racer = &g.players[city.owner];
        if agent.owner != crate::game::MIRRORED_SEAT
            || city.owner == agent.owner
            || !racer.alive
            || racer.is_minor
            || racer.is_free_city
            || racer.is_barbarian
            || !(racer.science_projects.contains("launch_moon_landing")
                || (racer.science_projects.contains("launch_earth_satellite")
                    && Self::other_racer_has_risky_disruption(g, spy, agent.owner, city.owner)))
            || racer.science_projects.contains("launch_mars_colony")
            || racer.science_projects.contains("exoplanet_expedition")
        {
            return false;
        }
        let Some(targets) = g
            .host_unit_facts
            .get(&spy)
            .and_then(|facts| facts.spy_targets.as_ref())
        else {
            return false;
        };
        let Some((success, fail)) = targets
            .get("disrupt_rocketry")
            .and_then(|t| t.success.zip(t.fail))
        else {
            return false;
        };
        let sure = |mission: &str| {
            targets
                .get(mission)
                .and_then(|quote| quote.success)
                .is_some_and(|odds| (0.999..=1.0).contains(&odds))
        };
        (0.0..=0.38).contains(&success)
            && (0.0..=1.0).contains(&fail)
            && success + fail <= 0.75
            && sure("listening_post")
            && !sure("gain_sources")
            && crate::mirror::modeled_major_player_count(g) == 6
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
        if self.native_long_shot_waits_for_mars(g, spy) {
            legal.retain(|action| {
                !matches!(action, Action::SpyMission { mission, .. }
                    if !matches!(mission.as_str(), "gain_sources" | "listening_post"))
            });
        } else if self.broad_disrupt_hold(g, spy) {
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
