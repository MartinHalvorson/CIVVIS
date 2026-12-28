//! Distinguish the seven BBG Expanded civilizations and five additional
//! leaders from the base game and the neutral historical roster.
use super::*;
use crate::leaders;
use civvis_rules::premier::expanded;

impl GameOptions {
    pub(super) fn expanded_roster(&self) -> bool {
        self.base_ruleset == BaseRuleset::CplPractice
            && self.leader_pool == LeaderPool::Civ6
            && !self.map_script.is_true_start()
    }

    pub(super) fn selected_leader(
        choice: &str,
        expanded: bool,
    ) -> Option<&'static leaders::Leader> {
        leaders::find(choice).or_else(|| {
            if expanded {
                expanded::find(choice)
            } else {
                None
            }
        })
    }
}

impl Game {
    /// Native host type for a drafted Expanded seat. Even a matching
    /// civilization name in an unrelated game cannot activate these rules.
    pub fn premier_leader(&self, pid: usize) -> Option<&'static expanded::Entry> {
        if self.base_ruleset != BaseRuleset::CplPractice || self.leader_pool != LeaderPool::Civ6 {
            return None;
        }
        let leader = expanded::entry(self.observed_leader_types.get(&pid)?)?;
        let player = self.players.get(pid)?;
        (player.is_major() && player.civ == leader.leader.civ).then_some(leader)
    }
}

mod powers;

#[cfg(test)]
mod tests;
