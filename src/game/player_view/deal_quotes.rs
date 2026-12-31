//! What every met rival would pay a seat for its goods, and ask for its own.
//!
//! A decision view hides a rival's lands, buildings and civics, so a seat
//! took each rival to hold no Luxury at all. It offered every one of them a
//! first copy of what it had spare, at a first copy's price, and never saw a
//! Luxury, a stock of iron or a Great Work it could buy. On its trade turns
//! the board refused nine in ten of the exchanges it chose.
//!
//! Civilization VI hides none of this: its deal screen lists the goods of a
//! met leader and answers "What would you give me for this?". This hands a
//! simulated seat's view the board's quotes on the turns it trades.

use super::*;

impl DealItems {
    /// The same goods, leaving both kinds of Gold out.
    fn same_goods(&self, other: &DealItems) -> bool {
        self.diplomatic_favor == other.diplomatic_favor
            && self.open_borders == other.open_borders
            && self.resources == other.resources
            && self.great_works == other.great_works
            && self.captured_spies == other.captured_spies
            && self.cities == other.cities
    }

    fn has_goods(&self) -> bool {
        !self.same_goods(&DealItems::default())
    }

    /// Its Gold at the value `Game::receive_items_value` gives it.
    fn gold_worth(&self) -> f64 {
        self.gold + 25.0 * self.gold_per_turn
    }
}

impl Game {
    /// An earlier quote vouches for the goods. Its price can change, as
    /// can either player's budget after another deal on the same turn.
    fn quoted_income_fits(&self, from: usize, to: usize, give: f64, request: f64) -> bool {
        if (give == 0.0 && request == 0.0) || !self.check_league_market(from) {
            return true;
        }
        give >= 0.0
            && request >= 0.0
            && (give == 0.0 || request == 0.0)
            && give <= self.available_deal_gpt(from) + 1e-9
            && request <= self.available_deal_gpt(to) + 1e-9
            && self.league_income_fits(from, to, give, request)
    }

    /// Whether a computer player may trade this turn: every sixth it looks at the
    /// whole market and every second it sells what it has spare; it sells at once
    /// when its Gold runs out, and buys a Luxury when a city wants for Amenities.
    /// Without the quotes it can only guess what a rival whose lands it cannot see
    /// would pay, and is turned down. The League's market keeps its own turns.
    fn may_trade_now(&self, pid: usize, ffa: bool) -> bool {
        let due = |every: u32| self.turn % every == pid as u32 % every;
        // EXPERIMENT: by coin a league seat asks on every turn. See `game/exp_gifts.rs`.
        if ffa && self.exp_swaps_every_turn(pid) {
            return true;
        }
        due(6) || !ffa && (due(2) || self.runs_out_of_gold(pid) || self.short_of_amenities(pid))
    }

    /// On trade turns the acting seat gets the market screen. A board
    /// that mirrors a host has its own readings.
    pub(super) fn post_deal_quotes(&self, pid: usize, view: &mut Game) {
        let ffa = self.simulated_cpl_ffa();
        if ffa && self.observed_by.is_some_and(|prior| prior != pid) {
            view.observed_luxury_adjustments = Default::default();
        }
        let player = &self.players[pid];
        if !player.is_major() || !self.host_observed.is_empty() || !self.may_trade_now(pid, ffa) {
            return;
        }
        if ffa && self.observed_by.is_none() {
            // The resource report gives us our total, including copies
            // supplied by a city-state whose fields the view omits. Carry
            // only the difference. A planned Plantation still adds a copy,
            // and a second look at this plan inherits the same correction.
            let ours = self.holdings(pid);
            let copies = self
                .rules
                .resources
                .keys()
                .copied()
                .filter(|&kind| self.is_luxury(kind))
                .map(|kind| (kind, ours.copies(kind)))
                .collect();
            view.observe_luxuries(pid, &copies);
        }
        // Only the committing board may consult the other party's private
        // stock and willingness to sign an FFA exchange.
        let mut quotes = self.gather_quick_deals(pid, !ffa);
        quotes.retain(|deal| !self.exp_lately_refused(pid, deal));
        view.deal_quotes = Some((pid, quotes));
    }

    /// Whether this is `pid`'s planning view on a turn it trades.
    pub(crate) fn has_deal_quotes(&self, pid: usize) -> bool {
        matches!(&self.deal_quotes, Some((seat, _)) if *seat == pid)
    }

    /// The quotes this view was given, less those a war has closed.
    pub(in crate::game) fn standing_deal_quotes(&self, viewer: usize) -> Option<Vec<QuickDeal>> {
        let (seat, quotes) = self.deal_quotes.as_ref()?;
        (*seat == viewer).then(|| {
            quotes
                .iter()
                .filter(|deal| {
                    if deal.direction == "swap" {
                        self.ffa_swap_stands(viewer, deal)
                    } else {
                        !self.is_at_war(viewer, deal.partner)
                    }
                })
                .filter(|deal| {
                    self.check_league_terms(viewer, &deal.offer, &deal.request)
                        .is_ok()
                        && self.quoted_income_fits(
                            viewer,
                            deal.partner,
                            deal.offer.gold_per_turn,
                            deal.request.gold_per_turn,
                        )
                })
                .cloned()
                .collect()
        })
    }

    /// What a quoted exchange is worth to `(from, to)`, for the quote's own
    /// goods at any price in Gold. `None` when it was not quoted.
    pub(in crate::game) fn quoted_trade_utilities(
        &self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
    ) -> Option<(f64, f64)> {
        let (seat, quotes) = self.deal_quotes.as_ref()?;
        if *seat != from || self.is_at_war(from, to) {
            return None;
        }
        let quote = quotes.iter().find(|deal| {
            deal.partner == to && deal.offer.same_goods(offer) && deal.request.same_goods(request)
        })?;
        if offer.gold > self.players[from].gold
            || request.gold > self.players[to].gold
            || !self.quoted_income_fits(from, to, offer.gold_per_turn, request.gold_per_turn)
        {
            return None;
        }
        let gained = (request.gold_worth() - offer.gold_worth())
            - (quote.request.gold_worth() - quote.offer.gold_worth());
        Some((quote.my_value + gained, quote.partner_value - gained))
    }

    /// Forget the quotes an exchange has outdated: that rival's, whose
    /// treasury moved, and every rival's for the same goods.
    pub(in crate::game) fn drop_spent_deal_quotes(
        &mut self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
    ) {
        if let Some((_, quotes)) = self.deal_quotes.as_mut().filter(|(seat, _)| *seat == from) {
            let outdated = |quoted: &DealItems, moved: &DealItems| {
                moved.has_goods() && quoted.same_goods(moved)
            };
            quotes.retain(|deal| {
                deal.partner != to
                    && !outdated(&deal.offer, offer)
                    && !outdated(&deal.request, request)
            });
        }
    }
}

#[cfg(test)]
mod tests;
