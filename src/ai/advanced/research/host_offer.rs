//! A research order names only a technology the live host's tree offers.
//!
//! The future era's prerequisites are drawn when the game is created and
//! shown a node at a time (`DLC/Expansion2/Data/Expansion2_Technologies.xml:249-256`,
//! `HiddenUntilPrereqComplete="true" RandomPrereqs="true"`). The mod exports
//! the nodes the host calls revealed with whether each can be researched now
//! (`research_tree`: `t`, `requires`, `can_research`); for every node it was
//! not shown the mirror keeps the simulator's own drawn layout. In that
//! layout a hidden node can look available, and the research goal then walked
//! onto it. The host refused each such order (`order_failed`) and research
//! for the turn was the host's own fallback:
//! - civvis-t7-20261123T123605Z t172: `TECH_PREDICTIVE_SYSTEMS`, which needed
//!   five technologies the seat did not know. No research order of ours took
//!   again until t186; the seven technologies between were the fallback's.
//! - 095636Z t171 `TECH_SEASTEADS`; 110117Z t169 `TECH_PREDICTIVE_SYSTEMS` and
//!   t174 `TECH_CYBERNETICS`; 074300Z t193 `TECH_ADVANCED_AI`; 162734Z t185
//!   `TECH_CYBERNETICS`, after which the fallback took Electricity.
//!
//! Where the board carries the host's answer, a technology is a candidate
//! only when the host says it can be researched, and a drawn (future-era)
//! node the host did not list is hidden. A fixed technology the export did
//! not list is unknown, not refused, except in two cases:
//! - Tech and Civic Shuffle hides every node the seat has no way to yet.
//! - Another mod took it out (Real Era Stop deletes what comes after the last
//!   era). The host lists every node it has revealed (`research_tree` and
//!   `civic_tree`, `CivvisControlAgent.lua`), so where it lists all that lead
//!   to a fixed one and the seat knows them all, that one would be there too.
//!
//! A board without the answer at all (a simulated game, an older export)
//! offers what the rules do, as before.

use super::*;
use crate::rules::TechSpec;

impl AdvancedAi {
    /// Whether the board carries the host's own answers for the seat's
    /// technologies. A simulated game's does not.
    pub(crate) fn host_answers_research(g: &Game, pid: usize) -> bool {
        g.host_research_eligibility
            .get(&pid)
            .is_some_and(|rows| !rows.is_empty())
    }

    /// Whether the host would take a research order for `tech`: its own
    /// `can_research` where the board carries the tree, and else whether the
    /// node may be there at all ([`Self::may_be_there`]).
    pub(crate) fn host_offers_research(g: &Game, pid: usize, tech: Name) -> bool {
        let rows = g.host_research_eligibility.get(&pid);
        let Some(rows) = rows.filter(|rows| !rows.is_empty()) else {
            return true;
        };
        rows.get(&tech).copied().unwrap_or_else(|| {
            let listed = g.host_research_prerequisites_revealed(tech);
            Self::may_be_there(g, g.rules.techs.get(tech.as_str()), listed, |parent| {
                g.players[pid].techs.contains(&parent)
                    && g.host_research_prerequisites_revealed(parent)
            })
        })
    }

    /// Whether the host would take a civic order for `civic`: its own
    /// `can_progress` where the board carries `civic_tree`, and else whether
    /// the node may be there at all ([`Self::may_be_there`]).
    pub(crate) fn host_offers_civic(g: &Game, pid: usize, civic: Name) -> bool {
        let rows = g.host_civic_eligibility.get(&pid);
        let Some(rows) = rows.filter(|rows| !rows.is_empty()) else {
            return true;
        };
        rows.get(&civic).copied().unwrap_or_else(|| {
            let listed = g.host_civic_prerequisites_revealed(civic);
            Self::may_be_there(g, g.rules.civics.get(civic.as_str()), listed, |parent| {
                g.players[pid].civics.contains(&parent)
                    && g.host_civic_prerequisites_revealed(parent)
            })
        })
    }

    /// Whether a node the host gave no answer for may be in this game and open
    /// to the seat. Not one that is hidden: a drawn node, or any under Tech
    /// and Civic Shuffle. Nor one that is not `listed` although all in front
    /// of it are and the seat has them (`passed`).
    fn may_be_there(
        g: &Game,
        spec: Option<&TechSpec>,
        listed: bool,
        passed: impl Fn(Name) -> bool,
    ) -> bool {
        !spec.is_some_and(|spec| {
            let gone = || {
                !listed
                    && !spec.repeatable
                    && !spec.requires.is_empty()
                    && spec.requires.iter().all(|parent| passed(*parent))
            };
            spec.random_prereqs || g.game_mode("GAMEMODE_TREE_RANDOMIZER") || gone()
        })
    }
}

#[cfg(test)]
mod tests;
