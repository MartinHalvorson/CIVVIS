//! Resolve adjacent card edits as one request in a simulated FFA. The
//! submitter can afford to open the deck only if the host still agrees.
use super::{Action, Game, OrderOutcome, OrderReceipt, SimultaneousCensus};
use crate::game::DuelTrades;

pub(super) fn one_confirmation(g: &Game, seat: usize) -> bool {
    g.duel_trades == Some(DuelTrades::CplFfa)
        && g.host_observed.is_empty()
        && g.players[seat].is_major()
}

pub(super) fn edit(a: &Action) -> bool {
    matches!(a, Action::UnslotPolicy { .. } | Action::SlotPolicy { .. })
}

// GovernmentScreen.lua:1383-1402,1559-1570. Confirm is hidden after
// PolicyChangeMade and disabled if any slot is empty. The host receives
// all removals and additions together. A clipped or refused edit must
// leave no part of that request on the real board, including the fee.
fn confirm(g: &mut Game, seat: usize, edits: &[Action]) -> bool {
    // A return to a former government leaves the old cards in storage
    // during Anarchy. There is no policy tab until a government is seated.
    if g.players[seat].government.is_none() || g.in_anarchy(seat) {
        return false;
    }
    let mut after = g.clone();
    for action in edits {
        if after.apply(seat, action).is_err() {
            return false;
        }
    }
    // A removal alone never checks the remaining cards against the
    // current slots. Reject the whole request if any would be displaced.
    if after.has_open_policy_slot(seat)
        || after.players[seat].policies == g.players[seat].policies
        || after.prune_policies_to_government(seat) != 0
    {
        return false;
    }
    *g = after;
    true
}

impl SimultaneousCensus {
    pub(super) fn confirm_policies(
        &mut self,
        g: &mut Game,
        seat: usize,
        edits: &[Action],
        rows: &mut [OrderReceipt],
        confirmed: bool,
    ) -> bool {
        let accepted = !confirmed && confirm(g, seat, edits);
        if accepted {
            self.applied += edits.len() as u64;
        } else {
            for action in edits {
                self.note_drop(action);
            }
        }
        for (row, action) in rows.iter_mut().zip(edits) {
            row.bound = Some(action.clone());
            row.outcome = if accepted {
                OrderOutcome::Committed
            } else {
                OrderOutcome::Dropped
            };
        }
        confirmed || accepted
    }
}

#[cfg(test)]
mod tests;
