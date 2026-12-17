//! `rocketry-before-the-landing`: a Science seat that trails the space race
//! opens the Rocketry beeline of `rival-launch-outranks-the-army-upgrade`
//! before any rival has landed a project, and the air surge's Advanced Flight
//! gives way to it.
//!
//! **Why (Indefinite Benchmarking Tourney, 2026-12-04).** The reviewer named
//! `spaceport-late-while-trailing-science` in 7 of 40 games played after
//! `rival-launch-outranks-the-army-upgrade` was armed (11-29). That gene was
//! on in all 7 and fired in all 7, but only once a rival had landed its first
//! project (t134-t154), and by then the wartime modernization arm had already
//! spent the research slot:
//! - civvis-t7-20261204T102701Z (Lv 8): Ballistics, Castles, Siege Tactics,
//!   Printing, Military Science, Rifling, Refining, Steel and Combustion took
//!   t95-t133 ("toward combustion, needed to modernize the standing army at
//!   war"), about 10,000 Science off the Rocketry path, while Kongo already
//!   led us by 10-14 technologies (36 against 26 at t90, 42 against 28 at
//!   t100). Rocketry came at t165, the Spaceport was ordered at t166 and never
//!   finished; the rival won at t168 with 3 of 4 launches.
//! - civvis-t7-20261204T053446Z (Lv 8): Ballistics at t117 and Castles to
//!   Military Science at t140-t143 (about 5,000 Science) while England,
//!   Georgia and Indonesia led us by 13-17 technologies. Rocketry came at
//!   t164; the Spaceport was ordered at t165 and never finished.
//! - civvis-t7-20261204T042251Z: Ballistics (t111) and Castles (t124), the
//!   same arm, before Macedon's first landing.
//!
//! In both 102701Z and 053446Z an appointed air surge then took a whole
//! technology, Advanced Flight (t158, t161), between Radio and Rocketry, after
//! the rival had landed: the air arm sits above every science arm.
//!
//! **What it does.** Off, it answers `None` and changes nothing. On, a Science
//! seat (the same admission as `rival-launch-outranks-the-army-upgrade`:
//! Science victory on, the space race open, Rocketry unknown) opens the
//! Rocketry goal in that gene's slot when
//! - a rival major has landed a space project (that gene's own trigger), or
//! - a met rival major stands a Spaceport we have seen, or
//! - the world is in the Industrial era or later and a met rival major leads
//!   us by [`SCIENCE_THREAT_TECH_LEAD`] or more technologies (the same pace
//!   reading `science-threat-denial` uses, from the host's public count).
//!
//! Before any landing the wartime modernization keeps one immediate upgrade:
//! a goal that is researchable now still owns the slot (Ballistics for the
//! Bombards at hand), a chain to a further tier does not. With the goal open,
//! an air surge whose next research is Advanced Flight yields that slot to
//! Rocketry; a ground recovery hand-off of the air arm keeps it. Every arm
//! above the gene's slot (walls, opening defenders, barbarian emergencies,
//! fuel, committed breakthroughs, named production technology) keeps its
//! place.

use super::science_threat_denial::SCIENCE_THREAT_TECH_LEAD;
use super::*;

/// The world era (0 = Ancient) from which a technology lead opens the race:
/// the Industrial era, when Rocketry's own prerequisites (Sanitation, Steam
/// Power) start to be researched.
const ROCKETRY_RACE_WORLD_ERA: usize = 4;

/// What opened the Rocketry goal before a landing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RocketryRaceSignal {
    /// This rival has landed this many space projects.
    Landed(usize, usize),
    /// This rival stands a Spaceport we have seen.
    SeenPad(usize),
    /// This rival leads us by this many technologies.
    TechLead(usize, usize),
}

impl AdvancedAi {
    /// The host's public technology count for `pid`.
    fn rocketry_race_public_techs(g: &Game, pid: usize) -> usize {
        g.observed_public_empire_stats
            .get(&pid)
            .and_then(|stats| stats.techs)
            .unwrap_or(g.players[pid].techs.len())
    }

    /// Why the race is open for `pid`, strongest signal first. `None` when no
    /// rival has landed, shows a pad or leads by the pace margin.
    pub(super) fn rocketry_race_signal(g: &Game, pid: usize) -> Option<RocketryRaceSignal> {
        if let Some((rival, landed)) = Self::rival_launch_leader(g, pid) {
            return Some(RocketryRaceSignal::Landed(rival, landed));
        }
        let rivals: Vec<usize> = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && !rival.is_minor
                    && !rival.is_barbarian
                    && !rival.is_free_city
                    && !g.shares_the_win(pid, rival.id)
                    && g.has_met(pid, rival.id)
            })
            .map(|rival| rival.id)
            .collect();
        if let Some(rival) = rivals
            .iter()
            .copied()
            .find(|rival| Self::science_denial_pad(g, pid, *rival).is_some())
        {
            return Some(RocketryRaceSignal::SeenPad(rival));
        }
        if g.world_era < ROCKETRY_RACE_WORLD_ERA {
            return None;
        }
        let ours = Self::rocketry_race_public_techs(g, pid);
        rivals
            .into_iter()
            .map(|rival| {
                (
                    Self::rocketry_race_public_techs(g, rival).saturating_sub(ours),
                    std::cmp::Reverse(rival),
                )
            })
            .filter(|(lead, _)| *lead >= SCIENCE_THREAT_TECH_LEAD)
            .max()
            .map(|(lead, std::cmp::Reverse(rival))| RocketryRaceSignal::TechLead(rival, lead))
    }

    /// `Some("rocketry")` while the gene is on, this seat races for Science
    /// with the space race open and Rocketry unknown, and the race reads open
    /// ([`Self::rocketry_race_signal`]). Before any landing, a wartime
    /// modernization goal that is researchable now keeps the slot.
    pub(super) fn rocketry_before_the_landing_goal(
        &self,
        g: &Game,
        pid: usize,
        wartime_modernization_goal: Option<&str>,
    ) -> Option<&'static str> {
        let rocketry = crate::name!("rocketry");
        if !self.rocketry_before_the_landing
            || self.space_race_excluded()
            || !g.victory_conditions.science
            || self.raced_target() != Some(VictoryTarget::Science)
            || !g.rules.techs.contains_key(rocketry)
            || g.players[pid].techs.contains(&rocketry)
        {
            return None;
        }
        let signal = Self::rocketry_race_signal(g, pid)?;
        let one_step_upgrade = wartime_modernization_goal.is_some_and(|goal| {
            !g.players[pid].techs.contains(&Name::new(goal))
                && g.rules.techs.get(goal).is_some_and(|spec| {
                    spec.requires
                        .iter()
                        .all(|need| g.players[pid].techs.contains(need))
                })
        });
        (matches!(signal, RocketryRaceSignal::Landed(..)) || !one_step_upgrade)
            .then_some("rocketry")
    }

    /// Whether the open Rocketry goal takes the air arm's slot: the gene is
    /// on, its goal is open, and the air arm's own pick is Advanced Flight
    /// (not a ground recovery hand-off).
    pub(super) fn rocketry_outranks_the_air_goal(
        rocketry_goal: Option<&str>,
        air_decision: (Option<Name>, Option<&str>),
    ) -> bool {
        rocketry_goal.is_some()
            && air_decision.0.is_none()
            && air_decision.1 == Some(super::air_surge::AIR_SURGE_GOAL_TECH)
    }

    /// The journal reason for a research step this gene chose.
    pub(super) fn rocketry_before_the_landing_reason(
        &self,
        g: &Game,
        pid: usize,
        step: &str,
    ) -> String {
        let civ = |rival: usize| g.players[rival].civ.clone();
        let why = match Self::rocketry_race_signal(g, pid) {
            Some(RocketryRaceSignal::Landed(rival, landed)) => {
                format!("{} has landed {landed} space project(s)", civ(rival))
            }
            Some(RocketryRaceSignal::SeenPad(rival)) => {
                format!("{} stands a Spaceport we have seen", civ(rival))
            }
            Some(RocketryRaceSignal::TechLead(rival, lead)) => {
                format!("{} leads us by {lead} technologies", civ(rival))
            }
            None => "the race is open".to_string(),
        };
        format!(
            "rocketry-before-the-landing: the {step} step toward rocketry; {why}, and our first \
             Spaceport waits on Rocketry, not on a further army tier or the bombers"
        )
    }
}

#[cfg(test)]
mod tests;
