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
            && (self.observed_by.is_none()
                || (self.items_are_valid(viewer, &deal.offer)
                    && deal
                        .offer
                        .resources
                        .keys()
                        .all(|kind| self.resource_access_count(viewer, kind) >= 2)
                    && deal
                        .request
                        .resources
                        .keys()
                        .all(|kind| self.resource_access_count(viewer, kind) == 0)))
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

    /// An observed seat can request exactly the listed goods. Reserve the
    /// offered copy across all partners and on subsequent looks at this plan.
    /// It receives neither goods nor a reply until the board resolves orders.
    pub(in crate::game) fn plan_ffa_swap(
        &mut self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> Result<(), String> {
        let listed = self.standing_deal_quotes(from).is_some_and(|quotes| {
            quotes.iter().any(|q| {
                q.direction == "swap"
                    && q.partner == to
                    && q.offer == *offer
                    && q.request == *request
            })
        });
        if !listed {
            return Err("luxury exchange unavailable".into());
        }
        self.drop_spent_deal_quotes(from, to, offer, request);
        Ok(())
    }

    /// Only the board can supply a quote. A seat uses the offers posted to
    /// its decision view, even when some rival resource tiles are in sight.
    pub(in crate::game) fn ffa_luxury_swaps(
        &self,
        viewer: usize,
        partners: &[usize],
        check_response: bool,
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
            // The other column of the deal screen shows MaxAmount. A rival
            // can use a copy from a city-state or a deal without listing it.
            let listed = self.exportable_luxuries(partner);
            let actual = check_response.then(|| self.holdings(partner));
            let copies = |kind| match &actual {
                Some(stock) => stock.copies(kind),
                None => listed.of(kind),
            };
            for receive in self.luxuries_of_their_own(partner) {
                if ours.copies(receive) > 0
                    || copies(receive) < 2
                    || !self.resource_visible_to(partner, receive)
                    || !self.resource_visible_to(viewer, receive)
                {
                    continue;
                }
                let mut request = DealItems::default();
                request.resources.insert(receive.to_string(), 1);
                for &send in &give {
                    if copies(send) > 0
                        || (check_response && !self.resource_visible_to(partner, send))
                    {
                        continue;
                    }
                    let mut offer = DealItems::default();
                    offer.resources.insert(send.to_string(), 1);
                    let my_value = if check_response {
                        let Ok((value, _)) = self.validate_trade(viewer, partner, &offer, &request)
                        else {
                            continue;
                        };
                        value
                    } else {
                        // Estimate both gains on our own scale. Even the sign
                        // of their gain could tell us about a private import.
                        self.resource_receive_value(viewer, receive.as_str(), 1)
                            - self.resource_give_cost(viewer, send.as_str(), 1)
                    };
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
