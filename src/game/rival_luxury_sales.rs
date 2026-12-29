//! What a live seat gets out of the luxury market, for a simulated one.
//!
//! The board quotes every spare Luxury of every met rival, each quote is
//! accepted, and rivals sell on their own trade turns too. So the measured
//! seat of a Deity batch held 3.0 bought luxuries at turn 80, where the live
//! seat held 0.6 (27 Deity games against RHAI, 2026-12-20 to 12-24), and its
//! cities had Amenities to spare that a live seat never has: with the market
//! closed to it, it made 8% less Production and 9% less Science at turn 100.
//!
//! The live seat asks for a luxury only while a city is short of Amenities
//! (`append_luxury_buy_order` in `civvis_orders`), and the rival refuses some of
//! those asks. `GameOptions::ai_luxury_sale_pct` holds the simulated seat to
//! the same.
//!
//! It also keeps rivals from calling the measured seat with a deal of any
//! kind. `bilateral_trade` settles a deal without asking the other side, so
//! rivals charged the seat for Open Borders 12 times a game by turn 90, and
//! for Great Works, Horses and Iron too. All 285 deals the live seat signed by
//! turn 101 (87 six-player Deity games, 2026-12-20 to 12-24) were its own
//! asks: it answers no trade offer a rival opens.

use super::*;

impl Game {
    /// Whether `viewer` may be quoted `deal` under `ai_luxury_sale_pct`.
    /// Always true when the option is unset and between two seats of the same
    /// kind. A rival is quoted nothing with a measured seat, and a measured
    /// seat everything but a luxury it has no need of. One draw per buyer and turn, from
    /// the seed: a replay repeats it, and a lower share buys on a subset of
    /// the same turns.
    pub(in crate::game) fn luxury_sale_stands(&self, viewer: usize, deal: &QuickDeal) -> bool {
        let Some(share) = self.ai_luxury_sale_pct else {
            return true;
        };
        if self.calibrated_rival_seat(viewer) && self.is_handicap_exempt(deal.partner) {
            return false;
        }
        if deal.category != "luxury" {
            return true;
        }
        let (buyer, seller) = if matches!(deal.direction.as_str(), "buy" | "swap") {
            (viewer, deal.partner)
        } else {
            (deal.partner, viewer)
        };
        if !self.is_handicap_exempt(buyer) || !self.calibrated_rival_seat(seller) {
            return true;
        }
        buyer == viewer
            && self.rival_agrees_to_sell(buyer, share)
            && self
                .player_city_ids(buyer)
                .iter()
                .any(|city| self.city_amenity_surplus(&self.cities[city]) < 0)
    }

    fn rival_agrees_to_sell(&self, buyer: usize, share: u32) -> bool {
        let mut draw = self.seed ^ (u64::from(self.turn) << 32) ^ ((buyer as u64) << 16) ^ 0x6c75;
        draw = (draw ^ (draw >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        draw = (draw ^ (draw >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        draw ^= draw >> 31;
        draw % 100 < u64::from(share)
    }

    /// The luxuries `pid` receives by deals still running, by kind.
    pub fn bought_luxuries(&self, pid: usize) -> usize {
        self.active_trade_deals
            .iter()
            .filter(|deal| deal.ends > self.turn)
            .flat_map(|deal| {
                let to = (deal.to == pid).then_some(&deal.offer.resources);
                let from = (deal.from == pid).then_some(&deal.request.resources);
                to.into_iter().chain(from).flatten()
            })
            .filter(|(resource, count)| {
                **count > 0
                    && self
                        .rules
                        .resources
                        .get(resource.as_str())
                        .is_some_and(|spec| spec.class == "luxury")
            })
            .map(|(resource, _)| resource)
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// Amenities over what they need, summed over `pid`'s cities: below zero,
    /// the empire is short.
    pub fn amenity_balance(&self, pid: usize) -> i64 {
        self.player_city_ids(pid)
            .iter()
            .map(|city| self.city_amenity_surplus(&self.cities[city]))
            .sum()
    }
}

#[cfg(test)]
mod tests;
