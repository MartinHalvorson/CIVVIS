//! Cashless offers for a simulated CPL free-for-all. The deal screen can
//! quote the exchange without showing either empire the other's land.

use crate::game::{Action, DealItems, DuelTrades, Game, QuickDeal};

impl Game {
    /// A quote for a human seat is an invitation to ask them. Observe the
    /// same quiet period as the action menu even after they have answered.
    pub(in crate::game) fn ffa_swap_stands(&self, viewer: usize, deal: &QuickDeal) -> bool {
        let partner = deal.partner;
        self.duel_trades == Some(DuelTrades::CplFfa)
            && self.players[partner].alive
            && self.has_met(viewer, partner)
            && !self.is_at_war(viewer, partner)
            && !self.waits_for_an_answer(viewer, partner, false)
            && (!self.is_human_seat(partner)
                || !self.offers_too_soon(
                    viewer,
                    &Action::Trade {
                        player: partner,
                        offer: Box::new(deal.offer.clone()),
                        request: Box::new(deal.request.clone()),
                    },
                ))
    }

    /// Only the board can supply a quote. A seat uses the offers posted to
    /// its decision view, even when some rival resource tiles are in sight.
    pub(in crate::game) fn ffa_luxury_swaps(
        &self,
        viewer: usize,
        partners: &[usize],
    ) -> Vec<QuickDeal> {
        if self.observed_by.is_some() || !self.host_observed.is_empty() {
            return Vec::new();
        }
        let ours = self.holdings(viewer);
        let give: Vec<_> = self
            .luxuries_of_their_own(viewer)
            .into_iter()
            .filter(|&kind| ours.copies(kind) > 1 && self.resource_visible_to(viewer, kind))
            .collect();
        if give.is_empty() {
            return Vec::new();
        }

        let mut deals = Vec::new();
        for &partner in partners {
            let theirs = self.holdings(partner);
            for receive in self.luxuries_of_their_own(partner) {
                if ours.copies(receive) > 0
                    || theirs.copies(receive) < 2
                    || !self.resource_visible_to(partner, receive)
                    || !self.resource_visible_to(viewer, receive)
                {
                    continue;
                }
                let mut request = DealItems::default();
                request.resources.insert(receive.to_string(), 1);
                for &send in &give {
                    if theirs.copies(send) > 0 || !self.resource_visible_to(partner, send) {
                        continue;
                    }
                    let mut offer = DealItems::default();
                    offer.resources.insert(send.to_string(), 1);
                    let Ok((my_value, _)) = self.validate_trade(viewer, partner, &offer, &request)
                    else {
                        continue;
                    };
                    // Both trade a spare for a first copy. Price that gain
                    // on our own scale for each party. The rival's exact
                    // value would disclose how many cities they have.
                    let deal = QuickDeal {
                        partner,
                        category: "luxury".into(),
                        item: receive.to_string(),
                        direction: "swap".into(),
                        offer,
                        request: request.clone(),
                        my_value,
                        partner_value: my_value,
                    };
                    if self.ffa_swap_stands(viewer, &deal) {
                        deals.push(deal);
                    }
                }
            }
        }
        deals
    }
}
