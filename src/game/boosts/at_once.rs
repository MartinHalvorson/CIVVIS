//! A boost comes the moment it is earned, not when the next turn begins.
//!
//! Civilization VI hears of each kill, improvement, purchase and meeting as it
//! happens. If the boost pays for the rest of what is under study, that is
//! finished on the spot, and what it opens can be built in the same turn. Of
//! 274 boosts in 400 logged games that came during our own turn to a study at
//! least 60% paid, 261 finished it at once.
//!
//! What a rival's turn earns is looked at as the next turn begins
//! (`check_boosts` in `turn.rs`), which comes to the same: it is before anything
//! can be done with it.

use super::*;

/// What a boost looks at that a unit on the move can change: its player and the cities, and,
/// while one asks for a second continent, how much of the map that player has seen.
type OnTheWay = (Option<u64>, u64, usize);

/// Whether an action can earn a boost.
pub(in crate::game) enum MayEarn {
    Nothing,
    /// Only if it found, met, took or destroyed something on its way.
    OnTheWay(OnTheWay),
    Something,
}

impl Game {
    /// Asked before `pid` takes `action`; for [`Game::earn_boosts_at_once`].
    pub(in crate::game) fn may_earn_a_boost(&self, pid: usize, action: &Action) -> MayEarn {
        // A live board hears of its boosts from the host, an arena studies on
        // its own, and a plan is not a deed.
        if self.planning_role != PlanningRole::Off
            || !self.host_observed.is_empty()
            || self.is_arena()
            || self.players.get(pid).is_none_or(|player| player.is_minor)
        {
            return MayEarn::Nothing;
        }
        match action {
            Action::Promote { .. } | Action::PromoteSpy { .. } if self.base_ruleset.uses_bbg() => {
                MayEarn::Something
            }
            Action::EndTurn
            | Action::Produce { .. }
            | Action::Research { .. }
            | Action::Civic { .. }
            | Action::Fortify { .. }
            | Action::Promote { .. }
            | Action::LinkUnits { .. }
            | Action::UnlinkUnits { .. }
            | Action::AirPatrol { .. }
            | Action::PriorityTarget { .. }
            | Action::SlotPolicy { .. }
            | Action::UnslotPolicy { .. }
            | Action::CongressVote { .. }
            | Action::CallSpecialSession { .. }
            | Action::ChooseDedication { .. }
            | Action::AssignSpy { .. }
            | Action::SpyMission { .. }
            | Action::PromoteSpy { .. }
            | Action::SpyEscape { .. }
            | Action::Denounce { .. }
            | Action::SendDelegation { .. }
            | Action::SendEmbassy { .. }
            | Action::RequestPromise { .. }
            | Action::ProposeDeal { .. }
            | Action::RejectDeal { .. }
            | Action::AssignGovernor { .. }
            | Action::AppointGovernor { .. }
            | Action::ReassignGovernor { .. }
            | Action::PromoteGovernor { .. }
            | Action::HealReligious { .. } => MayEarn::Nothing,
            Action::Move { .. }
            | Action::MoveTo { .. }
            | Action::Swap { .. }
            | Action::AirRebase { .. }
            | Action::Paradrop { .. }
            | Action::Jump { .. } => MayEarn::OnTheWay(self.found_on_the_way(pid)),
            _ => MayEarn::Something,
        }
    }

    fn found_on_the_way(&self, pid: usize) -> OnTheWay {
        (
            self.players.seat_epoch(pid),
            self.cities.generation(),
            if self.seeks_a_continent(pid) {
                self.players[pid].explored.len()
            } else {
                0
            },
        )
    }

    /// Give `pid` the boosts its last action earned, and finish what is under
    /// study if one of them pays for the rest of it.
    pub(in crate::game) fn earn_boosts_at_once(&mut self, pid: usize, may_earn: MayEarn) {
        match may_earn {
            MayEarn::Nothing => return,
            MayEarn::OnTheWay(before) if before == self.found_on_the_way(pid) => return,
            _ => {}
        }
        if !self.is_finished() && self.current == pid && self.players[pid].alive {
            self.earn_boosts_now(pid);
            // A boost can finish a city-state's quest.
            self.end_broken_levies();
        }
    }

    /// The same once the turn's own processing is done: a building it finished,
    /// a Citizen it brought or a technology it completed counts at once too.
    pub(in crate::game) fn earn_boosts_now(&mut self, pid: usize) {
        let count = |game: &Game| {
            let player = &game.players[pid];
            let known = player.techs.len() + player.civics.len();
            (
                known,
                player.boosted_techs.len() + player.boosted_civics.len(),
            )
        };
        let before = count(self);
        // What is learned may be the boost of something else.
        loop {
            let (known, _) = count(self);
            self.look_for_boosts(pid);
            if count(self).0 == known {
                break;
            }
        }
        if count(self) != before {
            self.query_memo.producible.borrow_mut().clear();
            self.query_memo.monopoly_context.borrow_mut().take();
            self.board_written();
        }
    }

    /// Look for boosts once, and finish what is under study if one of them pays
    /// for the rest of it.
    fn look_for_boosts(&mut self, pid: usize) {
        let unboosted = |game: &Game| {
            let player = &game.players[pid];
            let tech = player.research.as_deref().map(Name::new);
            let civic = player.civic.as_deref().map(Name::new);
            (
                tech.is_some_and(|tech| !player.boosted_techs.contains(&tech)),
                civic.is_some_and(|civic| !player.boosted_civics.contains(&civic)),
            )
        };
        let before = unboosted(self);
        self.check_boosts(pid);
        let after = unboosted(self);
        if before.0 && !after.0 {
            self.finish_paid_technology(pid);
        }
        if before.1 && !after.1 {
            self.finish_paid_civic(pid);
        }
    }
}

#[cfg(test)]
mod tests;
