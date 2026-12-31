//! A replan keeps the production the frame before it chose, while nothing it
//! was chosen from has moved.
//!
//! `ai::player` plans a turn up to three times: again after new sight, a
//! landed blow or a refused order. Every pass used to run the production
//! governor from the top, for the same cities with the same queues, and it
//! chose the same work. On six standard games (2026-12-22) that took a seventh
//! of the time spent planning a turn again; after a frame that had only bought
//! a unit or had a trade refused, 94 replans in 100 ordered no production.
//!
//! Only production is kept. Each purchase pass buys one thing and returns, so
//! the frames that follow the first are where a seat makes its second and
//! third purchase of the turn, as the live seat does. The first version of
//! this skipped the purchases too. Over 892 split games its seats ended with
//! 2.4% less score (z -2.6), 8% fewer wonders and 8% more Faith unspent.
//!
//! The first frame of a turn is no replan and plans in full, as the live seat's
//! first look does. Until 2026-12-27 it kept what the last frame of the turn before
//! had left: with no city idle and nothing bought, a seat of a simulated game could
//! go on for turns without weighing its production, an enemy at the gates or not.
//!
//! Inside Civilization VI a rival of the Workshop mod does the same: its later
//! looks at one turn are frames too, and planning production again was a fifth of
//! each (2026-12-27). There the bridge says so before each look
//! ([`AdvancedAi::expect_standing_production`]), and the first look of a turn
//! always plans in full. The live ladder's seat plans every look in full.
//!
//! Until 2026-12-30 the bridge said so only for a plan named `workshop:NAME`. New
//! Single Player games send plain victories, so their rivals weighed production in
//! every look. Any seat the computer plays keeps it now, whatever its plan is called.

use super::*;

impl AdvancedAi {
    /// Whether the last look at this turn settled the queues of the cities on the
    /// board that comes next. What the board shows decides the rest.
    pub fn expect_standing_production(&mut self, stands: bool) {
        self.production_stands = stands;
    }

    /// Whether the last plan kept the queues it found and weighed no production.
    pub fn kept_its_production(&self) -> bool {
        self.production_kept
    }
}

/// Whether the orders planned since `begin` and the queues now standing leave
/// the production governor nothing new to weigh: no city is idle, and the
/// frame has ordered nothing a queue is chosen from. A trade is not such an
/// order, because a refused one is proposed again in every frame, and neither
/// is a unit's upgrade.
pub(super) fn production_has_nothing_new(g: &Game, pid: usize, begin: usize) -> bool {
    g.player_city_ids(pid)
        .iter()
        .all(|city| !g.cities[city].queue.is_empty())
        && g.log.since(begin).all(|(seat, order)| {
            *seat != pid
                || matches!(
                    order,
                    Action::Trade { .. } | Action::ProposeDeal { .. } | Action::UpgradeUnit { .. }
                )
        })
}

#[cfg(test)]
mod tests;
