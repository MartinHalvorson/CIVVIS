//! Buying districts.
//!
//! A Governor in the city opens them, Reyna's Contractor for Gold and Moksha's Divine
//! Architect for Faith. The city then sells every district it could build, on the plot
//! named, and none it has begun: a placed district is completed with Production.

use super::*;

impl Shop<'_, '_> {
    /// What the city asks for the whole district on `pos` now, whether or not its owner has
    /// that much. `None` where it does not sell it for this currency.
    pub(in crate::game::actions) fn district_price(
        &self,
        district: Name,
        pos: Pos,
        currency: Currency,
    ) -> Option<f64> {
        let game = self.buyer.game;
        let item = Item::District { district, pos };
        let is_begun = game.map.get(pos)?.district_foundation.is_some();
        if is_begun || !self.sells_districts_for(currency) || !self.menu.offers(&item) {
            return None;
        }
        // The host's purchase menu prices a district too, when present.
        let price = match game.host_purchase_price(self.cid, &item, currency.name()) {
            Some(host) => host?,
            None => self.model_district_price(district, currency),
        };
        (!game.purchase_is_blocked(self.cid, &item)).then_some(price)
    }

    fn sells_districts_for(&self, currency: Currency) -> bool {
        let effect = match currency {
            Currency::Gold => crate::name!("gold_purchase_districts"),
            Currency::Faith => crate::name!("faith_purchase_districts"),
        };
        let Buyer {
            game, pid, player, ..
        } = self.buyer;
        let governors = &player.governor_roster;
        governors.values().any(|state| state.city == Some(self.cid))
            && game.governor_effect(*pid, self.cid, effect) > 0.0
    }

    /// A Suguba takes a fifth off here too (`SUGUBA_CHEAPER_DISTRICT_PURCHASE`), and
    /// `GetDistrictPurchaseCost` ends on a multiple of `PURCHASE_DIVISOR`.
    fn model_district_price(&self, district: Name, currency: Currency) -> f64 {
        let (game, buyer) = (self.buyer.game, self.buyer);
        let mut discount = self.district_discount();
        if game.base_ruleset.uses_bbg() {
            discount += game.governor_effect(
                buyer.pid,
                self.cid,
                crate::name!("district_purchase_discount_pct"),
            );
        }
        if currency == Currency::Gold {
            discount += buyer.government_discount(currency);
        }
        let cost = game.district_cost_for_placement(buyer.pid, &district);
        Game::round_purchase_cost(
            game.game_speed.scale(cost)
                * currency.per_production()
                * (1.0 - discount / 100.0).max(0.0),
        )
    }

    /// Every district the city sells that its owner can pay for, in the build menu's order.
    pub(in crate::game::actions) fn add_districts(&self, purchases: &mut Vec<Action>) {
        let currencies = [Currency::Faith, Currency::Gold];
        if !currencies.iter().any(|&c| self.sells_districts_for(c)) {
            return;
        }
        for item in self.buyer.game.producible_items(self.buyer.pid, self.cid) {
            let Item::District { district, pos } = item else {
                continue;
            };
            for currency in currencies {
                let price = self.district_price(district, pos, currency);
                if price.is_some_and(|price| self.is_affordable(price, currency)) {
                    purchases.push(Action::BuyDistrict {
                        city: self.cid,
                        district,
                        pos,
                        currency: currency.name().to_string(),
                    });
                }
            }
        }
    }
}
