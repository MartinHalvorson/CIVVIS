//! What a city sells its owner, for which currency, and at what price.
//!
//! [`Shop::unit_price`], [`Shop::building_price`] and [`Shop::district_price`] are the only
//! places that know. The list of purchases, a question about one price and the purchase
//! itself all ask them. On a live board the game's own purchase menu answers first.
//!
//! What a city can train or build comes from its build [`Menu`]; the shop adds what it
//! sells beyond that, and what it does not sell.

use super::*;
use crate::game::city::Menu;
use std::cell::OnceCell;

mod buildings;
mod districts;
#[cfg(test)]
mod host_tests;
mod units;

/// What one player brings to every purchase, each worked out when a price first needs it.
pub(super) struct Buyer<'a> {
    game: &'a Game,
    pub(super) pid: usize,
    player: &'a Player,
    monumentality: OnceCell<bool>,
    faith_buys_soldiers: OnceCell<bool>,
    warrior_monks: OnceCell<bool>,
    lahore: OnceCell<bool>,
    ngazargamu: OnceCell<bool>,
    valletta: OnceCell<bool>,
    government_discounts: OnceCell<[f64; 2]>,
    card_surcharge: OnceCell<f64>,
    missionary_discount: OnceCell<f64>,
    guru_discount: OnceCell<f64>,
    mercenary_factors: OnceCell<[f64; 2]>,
}

/// One city selling to its owner.
pub(super) struct Shop<'a, 'b> {
    pub(super) buyer: &'b Buyer<'a>,
    pub(super) cid: u32,
    city: &'a City,
    menu: Menu<'a>,
    preaches: OnceCell<bool>,
    has_jesuit_education: OnceCell<bool>,
    district_discount: OnceCell<f64>,
    encampment_discount: OnceCell<f64>,
    building_candidates: OnceCell<Vec<Name>>,
}

/// What a purchase is paid with.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::game) enum Currency {
    Gold,
    Faith,
}

impl Currency {
    pub(super) const ALL: [Self; 2] = [Self::Gold, Self::Faith];

    pub(super) fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|currency| currency.name() == name)
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Gold => "gold",
            Self::Faith => "faith",
        }
    }

    pub(super) fn held_by(self, player: &Player) -> f64 {
        match self {
            Self::Gold => player.gold,
            Self::Faith => player.faith,
        }
    }

    pub(super) fn purse_of(self, player: &mut Player) -> &mut f64 {
        match self {
            Self::Gold => &mut player.gold,
            Self::Faith => &mut player.faith,
        }
    }

    /// What a point of Production costs.
    fn per_production(self) -> f64 {
        match self {
            Self::Gold => 4.0,
            Self::Faith => 2.0,
        }
    }
}

impl<'a> Buyer<'a> {
    pub(super) fn of(game: &'a Game, pid: usize) -> Self {
        Self {
            game,
            pid,
            player: &game.players[pid],
            monumentality: OnceCell::new(),
            faith_buys_soldiers: OnceCell::new(),
            warrior_monks: OnceCell::new(),
            lahore: OnceCell::new(),
            ngazargamu: OnceCell::new(),
            valletta: OnceCell::new(),
            government_discounts: OnceCell::new(),
            card_surcharge: OnceCell::new(),
            missionary_discount: OnceCell::new(),
            guru_discount: OnceCell::new(),
            mercenary_factors: OnceCell::new(),
        }
    }

    /// Monumentality in a Golden Age.
    fn has_monumentality(&self) -> bool {
        *self
            .monumentality
            .get_or_init(|| self.game.dedication_active(self.pid, "monumentality"))
    }

    /// A city-state's own bonus, which its suzerain has.
    fn is_suzerain_of(&self, kept: &OnceCell<bool>, city_state: &str) -> bool {
        *kept.get_or_init(|| {
            self.game
                .grants_city_state_unique_bonus(self.pid, city_state)
        })
    }

    fn faith_buys_soldiers(&self) -> bool {
        *self
            .faith_buys_soldiers
            .get_or_init(|| self.game.faith_buys_land_soldiers(self.pid))
    }

    fn has_warrior_monks(&self) -> bool {
        *self
            .warrior_monks
            .get_or_init(|| self.game.player_has_warrior_monks_belief(self.pid))
    }

    fn government_discount(&self, currency: Currency) -> f64 {
        self.government_discounts.get_or_init(|| {
            let government = self.game.gov_effects(self.pid);
            [
                government.gold_purchase_discount_pct,
                government.faith_purchase_discount_pct,
            ]
        })[currency as usize]
    }

    /// Flower Power: every unit costs +100% to buy (ADJUST_UNITS_PURCHASE_COST
    /// -100 with IncludeCivilian) except a Rock Band, which keeps its
    /// normal price: live civvis-20261110T192354Z held the card t171-185
    /// and the band's Faith quote kept its +50 step (450 to 650).
    fn card_surcharge(&self) -> f64 {
        *self.card_surcharge.get_or_init(|| {
            self.game
                .policy_effect(self.pid, crate::name!("unit_purchase_cost_pct"))
        })
    }

    /// `HOLY_ORDER_MISSIONARY_DISCOUNT_MODIFIER` and
    /// `HOLY_ORDER_APOSTLE_DISCOUNT_MODIFIER` target only Missionaries
    /// and Apostles, not Inquisitors or Gurus.
    fn missionary_discount(&self) -> f64 {
        *self.missionary_discount.get_or_init(|| {
            self.game
                .own_religion_effect(self.pid, crate::name!("religious_unit_faith_discount_pct"))
        })
    }

    fn guru_discount(&self) -> f64 {
        *self.guru_discount.get_or_init(|| {
            if !self.game.cities.player_has_any_wonder(self.pid) {
                return 0.0;
            }
            self.game
                .empire_wonder_effect(self.pid, crate::name!("guru_purchase_discount_pct"))
        })
    }

    /// What the World Congress's Mercenary Companies resolution multiplies a price by.
    fn mercenary_factor(&self, currency: Currency) -> f64 {
        self.mercenary_factors.get_or_init(|| {
            Currency::ALL.map(|currency| {
                let side = self
                    .game
                    .congress_side("mercenary_companies", currency.name());
                1.0 + side.map_or(0.0, |side| side.soldier_cost_pct) / 100.0
            })
        })[currency as usize]
    }
}

impl<'a, 'b> Shop<'a, 'b> {
    /// Host purchase keys are sorted by their full spelling. Within one
    /// prefix that is the same order as the ruleset. An empty menu is an
    /// answer too, distinct from a city without a host menu.
    fn host_offers(&self, prefix: &'static str) -> Option<impl Iterator<Item = &str>> {
        let menu = self.buyer.game.host_purchasable.get(&self.cid)?;
        Some(menu.keys().filter_map(move |key| key.strip_prefix(prefix)))
    }

    /// `None` where the buyer does not own the city.
    pub(super) fn of(buyer: &'b Buyer<'a>, cid: u32) -> Option<Self> {
        let city = buyer.game.cities.get(&cid)?;
        (city.owner == buyer.pid).then(|| Self {
            buyer,
            cid,
            city,
            menu: Menu::of(buyer.game, buyer.pid, cid).for_sale(),
            preaches: OnceCell::new(),
            has_jesuit_education: OnceCell::new(),
            district_discount: OnceCell::new(),
            encampment_discount: OnceCell::new(),
            building_candidates: OnceCell::new(),
        })
    }

    /// What a district of the city takes off every price, as Mali's Suguba does.
    fn district_discount(&self) -> f64 {
        *self.district_discount.get_or_init(|| {
            self.buyer
                .game
                .city_district_effect(self.city, "gold_faith_purchase_discount_pct")
        })
    }

    /// The purchases of the EMPIRE block: preachers, then the buildings Faith buys. Only a
    /// full player has them.
    pub(super) fn add_empire_purchases(&self, keep_prices: bool, purchases: &mut Vec<Action>) {
        if self.buyer.player.is_minor {
            return;
        }
        for preacher in ["missionary", "apostle", "guru", "inquisitor"] {
            let unit = Name::new(preacher);
            purchases.extend(self.unit_purchase(unit, 0, Currency::Faith, keep_prices));
        }
        self.add_buildings(Currency::Faith, purchases);
    }

    /// Whether the owner has `price`.
    fn is_affordable(&self, price: f64, currency: Currency) -> bool {
        currency.held_by(self.buyer.player) + f64::EPSILON >= price
    }
}
