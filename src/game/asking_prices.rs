//! Everything the rivals would sell a person, each at the least its owner takes.
//!
//! [`Game::quick_deals`] is the market the computer players trade on: a quote
//! stands only where the engine finds that both sides gain, it splits the
//! difference between them, and it leaves out a seller's last copy and a good
//! the buyer has already. A person read the same list, so most of what a rival
//! owns never showed: its only Iron, a second Silk, every city, and anything
//! too dear for the treasury of the moment.
//!
//! A person says what a good is worth to them (`trade_still_stands`). So here
//! each good of each met rival has the owner's own price, whatever it is, and
//! says so when it is out of reach. No price at all means that no sum buys it:
//! the rules keep it out of every trade, and [`AskingPrice::why`] names the rule.

use super::*;

/// How a good stands with the person asking for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Asking {
    /// The trade in `offer` and `request` closes as it stands.
    Open,
    /// The price is more than the buyer can pay now.
    Short,
    /// Something other than Gold is in the way for now, and `why` says what.
    Waits,
    /// No sum buys it, and `why` says which rule keeps it out of trades.
    Never,
}

/// One good of one rival, and the least it would take for it.
#[derive(Clone, Debug, PartialEq)]
pub struct AskingPrice {
    pub partner: usize,
    pub category: &'static str,
    /// The resource, the kind of Great Work, or the id of the Spy or the city.
    pub item: String,
    pub request: DealItems,
    /// In whole Gold at once. `None` for [`Asking::Never`].
    pub price: Option<f64>,
    /// What the buyer pays it with: Gold at once as far as it goes, the rest by the turn.
    pub offer: DealItems,
    /// How much Gold the buyer lacks, with all the income they could pledge.
    pub short: f64,
    /// What the engine reckons the good is worth to the buyer.
    pub worth: f64,
    pub asking: Asking,
    pub why: Option<&'static str>,
}

/// The most of a stock that changes hands in one of these: a rival's block of
/// a strategic resource in [`Game::quick_deals`], and its Favor.
const BLOCK: i32 = 10;

/// What an owner has to gain before it signs (`Game::validate_trade`).
const GAIN: f64 = 0.25;

impl Game {
    /// What every rival `buyer` can trade with would sell, cheapest first
    /// within a rival. `knows_city` says whether the buyer knows
    /// a city as its owner's: the others are left out, so that no price tells
    /// of a hidden city, or of one that has changed hands unseen.
    ///
    /// Empty where no Gold may change hands (`duel_bars_gold`), and on a board
    /// that mirrors a host, which does not know what the rivals hold.
    pub fn asking_prices(
        &self,
        buyer: usize,
        knows_city: impl Fn(u32, usize) -> bool,
    ) -> Vec<AskingPrice> {
        let trades = |pid: usize| {
            self.players
                .get(pid)
                .is_some_and(|player| player.alive && player.is_major())
        };
        if !trades(buyer) || self.duel_bars_gold() || !self.host_observed.is_empty() {
            return Vec::new();
        }
        let _memo = self.query_memo();
        let mut prices = Vec::new();
        for partner in 0..self.players.len() {
            if partner == buyer
                || !trades(partner)
                || !self.has_met(buyer, partner)
                || self.is_at_war(buyer, partner)
            {
                continue;
            }
            let first = prices.len();
            let mut ask = |category, item: String, request: DealItems| {
                prices.push(self.asking_price(buyer, partner, category, item, request));
            };
            self.resources_held(buyer, partner, &mut ask);
            for (kind, count) in self.works_held(partner) {
                if count > 0 {
                    let mut request = DealItems::default();
                    request.great_works.insert(kind.to_string(), 1);
                    ask("great_work", kind.to_string(), request);
                }
            }
            let ours = |spy: &&Spy| spy.owner == buyer && spy.captured_by == Some(partner);
            for spy in self.spies.values().filter(ours) {
                let request = DealItems {
                    captured_spies: vec![spy.id],
                    ..DealItems::default()
                };
                ask("recover_spy", spy.id.to_string(), request);
            }
            let favor = self.players[partner].diplomatic_favor.floor();
            if favor >= 1.0 {
                let request = DealItems {
                    diplomatic_favor: favor.min(f64::from(BLOCK)),
                    ..DealItems::default()
                };
                ask("favor", "diplomatic_favor".into(), request);
            }
            // Borders that nobody guards yet are open for nothing.
            if self.tree_effect(partner, "open_borders") > 0.0
                && !self.has_open_borders(buyer, partner)
            {
                let request = DealItems {
                    open_borders: true,
                    ..DealItems::default()
                };
                ask("agreement", "open_borders".into(), request);
            }
            for city in self.player_city_ids(partner) {
                // One just taken is not its captor's until they keep it.
                if knows_city(city, partner) && self.cities[&city].captured_from.is_none() {
                    let request = DealItems {
                        cities: vec![city],
                        ..DealItems::default()
                    };
                    ask("city", city.to_string(), request);
                }
            }
            prices[first..].sort_by_shared(|left, right| {
                let price = |row: &AskingPrice| row.price.unwrap_or(f64::INFINITY);
                price(left).total_cmp(&price(right))
            });
        }
        prices
    }

    /// Every luxury and strategic resource `partner` has any of, as far as the
    /// buyer knows the resource too.
    fn resources_held(
        &self,
        buyer: usize,
        partner: usize,
        ask: &mut impl FnMut(&'static str, String, DealItems),
    ) {
        let holdings = self.holdings(partner);
        for (&resource, spec) in &self.rules.resources {
            let (category, block) = match spec.class.as_str() {
                "luxury" => ("luxury", 1),
                "strategic" => ("strategic", BLOCK),
                _ => continue,
            };
            if !self.resource_visible_to(buyer, resource)
                || !self.resource_visible_to(partner, resource)
            {
                continue;
            }
            let amount = holdings.available(resource).min(block);
            if amount > 0 {
                let mut request = DealItems::default();
                request.resources.insert(resource.to_string(), amount);
                ask(category, resource.to_string(), request);
            }
        }
    }

    /// The Great Works `partner` has on show, by kind.
    fn works_held(&self, partner: usize) -> [(&'static str, i32); 6] {
        [
            "writing",
            "art",
            "religious_art",
            "artifact",
            "music",
            "relic",
        ]
        .map(|kind| {
            let housed = self.housed_great_work_count(partner, kind);
            (kind, housed.min(self.great_work_inventory(partner, kind)))
        })
    }

    fn asking_price(
        &self,
        buyer: usize,
        partner: usize,
        category: &'static str,
        item: String,
        request: DealItems,
    ) -> AskingPrice {
        let mut row = AskingPrice {
            partner,
            category,
            item,
            price: None,
            offer: DealItems::default(),
            short: 0.0,
            worth: self.receive_items_value(buyer, partner, &request),
            asking: Asking::Never,
            why: self.kept_out_of_trades(buyer, partner, &request),
            request,
        };
        if row.why.is_some() {
            return row;
        }
        let least = self.give_items_cost(partner, buyer, &row.request) + GAIN;
        if !least.is_finite() {
            row.why = Some("Not theirs to sell");
            return row;
        }
        row.price = Some(least.floor() + 1.0);
        (row.offer, row.short) = self.payment_for(buyer, least);
        row.why = self.in_the_way(buyer, partner, &row.request);
        row.asking = if row.why.is_some() {
            Asking::Waits
        } else if row.short > 0.0 {
            Asking::Short
        } else if self
            .validate_trade(buyer, partner, &row.offer, &row.request)
            .is_ok()
        {
            Asking::Open
        } else {
            row.why = Some("The two of you cannot make this trade now");
            Asking::Waits
        };
        row
    }

    /// The smallest payment worth more than `least`, and the Gold `buyer` is short of it.
    /// Short of it, the payment is the whole price at once.
    fn payment_for(&self, buyer: usize, least: f64) -> (DealItems, f64) {
        let price = least.floor() + 1.0;
        let purse = self.players[buyer].gold.floor().max(0.0);
        let at_once = |gold: f64| DealItems {
            gold,
            ..DealItems::default()
        };
        if purse >= price {
            return (at_once(price), 0.0);
        }
        // Twenty-five Gold now is worth one a turn (`receive_items_value`).
        let tenths = ((least - purse) / 2.5).floor() + 1.0;
        let pledge = (self.available_deal_gpt(buyer) * 10.0 + 1e-6).floor();
        if tenths <= pledge {
            let payment = DealItems {
                gold_per_turn: tenths / 10.0,
                ..at_once(purse)
            };
            return (payment, 0.0);
        }
        (
            at_once(price),
            (price - purse - pledge * 2.5).max(1.0).ceil(),
        )
    }

    /// The rule that keeps `request` out of every trade between the two, if one does.
    fn kept_out_of_trades(
        &self,
        buyer: usize,
        partner: usize,
        request: &DealItems,
    ) -> Option<&'static str> {
        if self
            .check_league_terms(buyer, &DealItems::default(), request)
            .is_err()
        {
            return Some("This table's trade rules leave it out");
        }
        let city = self.cities.get(request.cities.first()?)?;
        if self.city_is_kept_out_of_deals(city) {
            return Some("A capital changes hands in no trade");
        }
        if self.player_city_ids(partner).len() == 1 {
            return Some("Their only city");
        }
        let elsewhere = city.occupied_from.is_some_and(|loser| loser != buyer);
        elsewhere.then_some("Occupied: it can only go back to whom it was taken from")
    }

    /// What stops `request` for now though it has a price, other than the price.
    fn in_the_way(
        &self,
        buyer: usize,
        partner: usize,
        request: &DealItems,
    ) -> Option<&'static str> {
        if !self.strategic_receipts_fit(buyer, request) {
            return Some("Your stockpile of it is full");
        }
        if !self.great_work_receipts_fit(buyer, request, &DealItems::default()) {
            return Some("You have no free slot for it");
        }
        if request.open_borders && self.tree_effect(buyer, "open_borders") <= 0.0 {
            return Some("You need Early Empire first");
        }
        let damaged = request.cities.iter().any(|id| {
            let city = &self.cities[id];
            city.owner == partner && city.occupied_from.is_none() && self.city_bears_damage(city)
        });
        damaged.then_some("Damaged: it can be sold once it is repaired")
    }
}

#[cfg(test)]
mod tests;
