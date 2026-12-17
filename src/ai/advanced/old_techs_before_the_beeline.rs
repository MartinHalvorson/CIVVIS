//! `old-techs-before-the-beeline`: the research slot goes back for old
//! technologies before it walks the next step of a long beeline. Two arms,
//! both judged against the world era (the host's `world_era`, so live and
//! native read the same clock):
//!
//! 1. **Army upgrades.** A land combat unit we own whose next upgrade is
//!    locked behind a technology from an era the world has already left
//!    (`tech era + ARMY_UPGRADE_ERAS_BEHIND <= world era`) makes that
//!    technology the goal. The one locking the most such units wins (ties:
//!    the cheaper path). Recon units are left to the explorers.
//! 2. **Old-era backlog.** Any legal technology two or more eras behind the
//!    world (`tech era + BACKLOG_ERAS_BEHIND <= world era`) is researched,
//!    cheapest first, until none is left. That is "claiming the previous
//!    eras back after some time": a skipped tech gets one whole world era of
//!    grace, then comes due.
//!
//! The rule sits in the forced-goal chain directly ahead of the air surge's
//! beeline (behind the walls, openings, conversion, appointed war, faith,
//! decisive-window and siege-tier arms), so it also ranks ahead of every lane
//! beeline below the air surge. It yields when the Bomber's own technology is
//! the next legal step (`air_surge_missing_techs <= 1`) and while a committed
//! launch chain owns research: `first-launch-keeps-research`'s first launch
//! after Rocketry, or the endgame after the Moon Landing.
//!
//! **Why (operator, 2026-11-02, live Lv 6 Emperor civvis-20261102T163456Z,
//! Inca).** The air-surge beeline admits every legal step toward Advanced
//! Flight past the rolling three-era window, and it ranks above the wartime
//! modernization, so research reached Flight t127, Radio t132 and Advanced
//! Flight t138 while Iron Working waited until t116 and Machinery until t139
//! (Ballistics t146, Rifling t151). The world entered the Medieval era at t61,
//! the Renaissance at t82, the Industrial at t102 and the Modern at t125:
//! under this rule Iron Working (Classical) comes due at t61, Machinery
//! (Medieval) at t82, and every Medieval technology at t102. With no Swordsman or
//! Crossbowman unlocked, the seat bought 12 Warriors with Gold (t81-114) and
//! 12 Archers with Faith (t121-138) as its capture bodies and ranged line for
//! the siege of Hattin, which it never took; Archers and a Warrior were still
//! in the field at t175, in the Information era. Operator: "We probably
//! shouldn't be teching so far ahead to bombers that we can't upgrade archers
//! or warriors. We should also be claiming all techs from previous eras back
//! after some time."

use super::*;

/// Which arm named the technology.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OldTechReason {
    /// `units` of ours wait on the technology to upgrade into `successor`.
    ArmyUpgrade {
        held: Name,
        successor: Name,
        units: usize,
    },
    /// A technology `eras` eras behind the world.
    Backlog { eras: usize },
}

/// The rule's pick: the goal technology and why.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OldTechPick {
    pub(crate) tech: Name,
    pub(crate) reason: OldTechReason,
}

impl AdvancedAi {
    /// Journal the rule's pick (only when it owns the slot) and return the
    /// technology for `goal_pick` to walk.
    pub(super) fn old_tech_pick(&self, g: &Game, pick: &OldTechPick) -> &'static str {
        let era_name = |tech: Name| {
            g.rules
                .techs
                .get(&tech)
                .and_then(|spec| crate::rules::ERA_NAMES.get(spec.era))
                .copied()
                .unwrap_or("?")
        };
        match pick.reason {
            OldTechReason::ArmyUpgrade {
                held,
                successor,
                units,
            } => {
                think!(self.journal(), Research, Decision, "The army's upgrade before the beeline";
                       "old-techs-before-the-beeline: {} {} unit(s) wait on {} ({} era) to upgrade into {}, and the world is in the {} era",
                       units, plain(held.as_str()), plain(pick.tech.as_str()), era_name(pick.tech),
                       plain(successor.as_str()),
                       crate::rules::ERA_NAMES.get(g.world_era).copied().unwrap_or("?"));
            }
            OldTechReason::Backlog { eras } => {
                think!(self.journal(), Research, Decision, "An old era's backlog before the beeline";
                       "old-techs-before-the-beeline: {} is a {} technology, {} eras behind the world; clearing the backlog before the next beeline step",
                       plain(pick.tech.as_str()), era_name(pick.tech), eras);
            }
        }
        pick.tech.as_str()
    }
}

#[cfg(test)]
mod tests;
