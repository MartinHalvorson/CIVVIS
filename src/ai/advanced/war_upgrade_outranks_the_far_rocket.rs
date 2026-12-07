//! `war-upgrade-outranks-the-far-rocket`: while a major war reaches our
//! cities, a Science seat whose Rocketry beeline is still far takes the army
//! upgrade a few turns of research away before it walks on toward Rocketry.
//!
//! **Why (T11/T12 Deity, 2026-12-06/07).** `rival-launch-outranks-the-army-upgrade`
//! and `rocketry-before-the-landing` were written for a seat a few
//! technologies short of Rocketry (their games ran Radio to Rocketry). Live,
//! they open in the Medieval era: across 90 Deity games they chose 348
//! research steps in 35 games, and 326 of those came while the seat knew fewer
//! than 40 technologies (median about 30), with Rocketry dozens of
//! technologies away. Some of them came at war, with our cities falling:
//! - civvis-t12-20261207T124703Z (Korea, 26 techs, Greece 40, Cree 53 and
//!   landing): Greece declared at t99 and brought Bombards to Seoul. The seat
//!   researched Mass Production (t99), Industrialization (t101) and Steam
//!   Power (t110) "toward rocketry" while its army was ten Archers, three
//!   Warriors and three Pikemen. Iron Working (48 Science left) and Machinery
//!   (49 left, the Crossbowman) were under two turns of its 57 Science a turn.
//!   Seoul fell at t105 and five more cities by t115.
//! - civvis-t11-20261206T131353Z: thirteen Rocketry steps at war, t96-t150,
//!   from 24 to 39 techs, rivals 35-65.
//!
//! **What it does.** Off, it answers `None` and changes nothing. On, the
//! wartime modernization goal (the one-generation upgrade at least two of our
//! land soldiers wait on, already researched only while a major war is on)
//! takes the slot of the open Rocketry goal when all of these hold:
//! - a city of ours was attacked within [`FAR_ROCKET_ATTACK_MEMORY`] turns;
//! - the upgrade and its unknown prerequisites cost at most
//!   [`FAR_ROCKET_UPGRADE_TURNS`] turns of our Science;
//! - Rocketry and its unknown prerequisites still cost at least
//!   [`FAR_ROCKET_MIN_TURNS`] turns of it.
//!
//! It walks one generation at a time (the modernization reads the next
//! successor once the upgrade is known) and hands the slot back the turn any
//! condition fails. Every arm above the Rocketry goal keeps its place.

use super::*;

/// A city of ours attacked within this many turns keeps the war at our gates.
pub(super) const FAR_ROCKET_ATTACK_MEMORY: u32 = 5;

/// The army upgrade's whole remaining path, in turns of our Science.
pub(super) const FAR_ROCKET_UPGRADE_TURNS: f64 = 3.0;

/// Rocketry's whole remaining path, in turns of our Science, at or past which
/// the beeline is far enough to wait for the upgrade.
pub(super) const FAR_ROCKET_MIN_TURNS: f64 = 15.0;

/// What the gene read when it took the slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FarRocketUpgrade {
    /// The wartime modernization goal that takes the slot.
    pub tech: Name,
    /// Its remaining path cost, in Science.
    pub upgrade_cost: f64,
    /// Rocketry's remaining path cost, in Science.
    pub rocket_cost: f64,
    /// Our Science a turn.
    pub science: f64,
    /// The most recently attacked city of ours.
    pub city: u32,
}

impl AdvancedAi {
    /// The wartime modernization goal that takes the open Rocketry goal's
    /// slot, or `None` (gene off, no Rocketry goal, no modernization goal, no
    /// city of ours attacked lately, the upgrade too dear or Rocketry near).
    pub(super) fn war_upgrade_before_the_far_rocket(
        &self,
        g: &Game,
        pid: usize,
        rocket_goal: Option<&str>,
        modernization_goal: Option<Name>,
    ) -> Option<FarRocketUpgrade> {
        if !self.war_upgrade_outranks_the_far_rocket {
            return None;
        }
        let rocket = Name::new(rocket_goal?);
        let tech = modernization_goal?;
        if g.players[pid].techs.contains(&tech) || g.players[pid].techs.contains(&rocket) {
            return None;
        }
        let city = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                let attacked = g.cities[cid].last_attacked;
                attacked > 0 && g.turn.saturating_sub(attacked) <= FAR_ROCKET_ATTACK_MEMORY
            })
            .max_by_key(|cid| (g.cities[cid].last_attacked, std::cmp::Reverse(*cid)))?;
        let science = Self::empire_science(g, pid).max(1.0);
        let upgrade_cost = Self::war_remaining_research_cost(g, pid, tech);
        if upgrade_cost > FAR_ROCKET_UPGRADE_TURNS * science {
            return None;
        }
        let rocket_cost = Self::war_remaining_research_cost(g, pid, rocket);
        if rocket_cost < FAR_ROCKET_MIN_TURNS * science {
            return None;
        }
        Some(FarRocketUpgrade {
            tech,
            upgrade_cost,
            rocket_cost,
            science,
            city,
        })
    }

    /// The journal reason for a research step this gene chose.
    pub(super) fn war_upgrade_far_rocket_reason(
        g: &Game,
        pick: &FarRocketUpgrade,
        step: &str,
    ) -> String {
        format!(
            "war-upgrade-outranks-the-far-rocket: the {step} step toward {}, the army's next \
             generation at war; {} was attacked on turn {}, the upgrade is {:.1} turns of our \
             {:.0} Science and Rocketry {:.0}",
            pick.tech.as_str().replace('_', " "),
            g.cities[&pick.city].name,
            g.cities[&pick.city].last_attacked,
            pick.upgrade_cost / pick.science,
            pick.science,
            pick.rocket_cost / pick.science,
        )
    }
}
