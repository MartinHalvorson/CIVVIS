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
//! not list is unknown, not refused. But the host lists every technology it
//! has revealed (`research_tree`, `CivvisControlAgent.lua`), so where it lists
//! all that lead to a fixed one, the seat knows them all, and that one is still
//! not there, it is not in this game: another mod took it out (Real Era Stop
//! deletes what comes after the last era), or Tech and Civic Shuffle hides
//! it. A board without the answer at all (a simulated game, an older export)
//! offers what the rules do, as before.

use super::*;

impl AdvancedAi {
    /// Whether the host would take a research order for `tech`: its own
    /// `can_research` where the board carries the tree; a drawn node it did
    /// not list is hidden, and a fixed one missing right behind technologies
    /// it did list and the seat knows is gone; `true` for anything else it
    /// did not answer for.
    pub(super) fn host_offers_research(g: &Game, pid: usize, tech: Name) -> bool {
        let Some(rows) = g
            .host_research_eligibility
            .get(&pid)
            .filter(|rows| !rows.is_empty())
        else {
            return true;
        };
        match rows.get(&tech) {
            Some(can) => *can,
            None => !g.rules.techs.get(tech.as_str()).is_some_and(|spec| {
                let passed = |parent: &Name| {
                    g.players[pid].techs.contains(parent)
                        && g.host_research_prerequisites_revealed(*parent)
                };
                spec.random_prereqs
                    || !spec.requires.is_empty()
                        && !g.host_research_prerequisites_revealed(tech)
                        && spec.requires.iter().all(passed)
            }),
        }
    }

    /// Whether the host would take a civic order for `civic`: its own
    /// `can_progress` where the board carries `civic_tree`; a hidden node it
    /// did not list is withheld when randomized or under Tech & Civic Shuffle.
    pub(crate) fn host_offers_civic(g: &Game, pid: usize, civic: Name) -> bool {
        let Some(rows) = g
            .host_civic_eligibility
            .get(&pid)
            .filter(|rows| !rows.is_empty())
        else {
            return true;
        };
        match rows.get(&civic) {
            Some(can) => *can,
            None => {
                !g.game_mode("GAMEMODE_TREE_RANDOMIZER")
                    && !g
                        .rules
                        .civics
                        .get(civic.as_str())
                        .is_some_and(|spec| spec.random_prereqs)
            }
        }
    }
}

#[cfg(test)]
mod tests;
