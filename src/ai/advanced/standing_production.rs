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
//! The live bridge never sets the flag: it plans every frame in full.

use super::*;

/// What the first half of a turn hands the second, across production.
pub(super) struct AfterProduction {
    pub(super) active_victory_target: Option<VictoryTarget>,
    pub(super) lane_delegating: bool,
    pub(super) surprise_defense_purchase: bool,
    pub(super) held_acropolis_site: Option<culture_theater_first::CultureSiteReservation>,
    pub(super) first_keshig_queues: native_duel_first_keshig::NativeDuelFirstKeshigQueues,
    pub(super) screened_first_campus: native_screened_first_campus::ScreenedCampusOpening,
    pub(super) builder_review: Option<builder_policy::BuilderReview>,
    pub(super) upkeep_review: Option<host_government_deck::UpkeepReview>,
    pub(super) campus_review: Option<campus_policy::CampusReview>,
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
