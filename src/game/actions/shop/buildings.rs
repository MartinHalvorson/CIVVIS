//! Buying buildings.
//!
//! A city sells for Gold most of what it can build ([`takes_gold`]). Faith buys a worship
//! building where its religion has the belief, and what it can build where something of
//! its owner's or its religion's allows it ([`Shop::takes_faith_for_building`]).

use super::*;
use crate::rules::BuildingSpec;

/// Whether the game sells the building for Gold in any city.
fn takes_gold(game: &Game, spec: &BuildingSpec) -> bool {
    let guards_the_coast = |effect: &f64| *effect > 0.0;
    !spec.wonder
        // The nine worship buildings are the only ones the game sells for
        // Faith and not for Gold (`PurchaseYield="YIELD_FAITH"`).
        && spec.worship_belief.is_none()
        // Walls and the Flood Barrier have no `PurchaseYield` at all.
        && spec.outer_defense <= 0
        && !spec
            .effects
            .get("protect_coastal_lowlands")
            .is_some_and(guards_the_coast)
        && family_of(game, spec) != crate::name!("government_plaza")
}

/// The kind of district the building stands in.
fn family_of(game: &Game, spec: &BuildingSpec) -> Name {
    spec.district
        .map_or(crate::name!("city_center"), |district| {
            game.district_family(district)
        })
}

impl Shop<'_, '_> {
    /// What the city asks for the building now, whether or not its owner has that much.
    /// `None` where it does not sell it for this currency.
    pub(in crate::game::actions) fn building_price(
        &self,
        building: Name,
        currency: Currency,
    ) -> Option<f64> {
        let game = self.buyer.game;
        let spec = game.rules.buildings.get_interned(building)?;
        if self.city.buildings.contains(&building) {
            return None;
        }
        let item = Item::Building { building };
        // ★ The host's own answer first. When the export carried this city's
        // purchase menu (`StateCity::purchasable`) the price is the engine's
        // `GetPurchaseCost` and an item off the menu is not for sale; the
        // model's rules below are what the board falls back on without it.
        let price = match game.host_purchase_price(self.cid, &item, currency.name()) {
            Some(host) => host?,
            None => {
                let is_sold = match currency {
                    Currency::Gold => self.menu.offers(&item) && takes_gold(game, spec),
                    Currency::Faith => {
                        self.sells_worship_house(building, spec)
                            || (self.takes_faith_for_building(building, spec)
                                && self.menu.offers(&item))
                    }
                };
                if !is_sold {
                    return None;
                }
                self.model_building_price(building, spec, currency)
            }
        };
        // ⚠ The build menu reads `blocked_production`; a PURCHASE refusal lands
        // in `blocked_purchases`, a different set with a different meaning —
        // "the host will not sell this here right now" rather than "this city
        // cannot build it". Without this the two never met and a refused
        // purchase was re-offered every turn.
        (!game.purchase_is_blocked(self.cid, &item)).then_some(price)
    }

    /// Whether the city's religion opens this worship building to it. It is bought and
    /// never built, so its needs are asked here.
    fn sells_worship_house(&self, building: Name, spec: &BuildingSpec) -> bool {
        let game = self.buyer.game;
        let has_district = |district| game.city_has_district_family(self.city, district);
        spec.worship_belief.is_some()
            && game.worship_house_is_open(self.cid, self.city, building)
            && spec.district.is_none_or(has_district)
            && spec
                .requires
                .iter()
                .all(|&required| game.city_has_building_family(self.city, required))
    }

    /// Whether Faith buys a building that the city can build.
    ///
    /// Valletta sells every building of the City Center and the Encampment,
    /// the Walls and the Flood Barrier included, which have no `PurchaseYield`
    /// and are sold to nobody for Gold. In 240 logged games of December 17 to
    /// 25, 2026, its Suzerain was offered Walls on 2,062 readings in 13 games
    /// and bought 69. Two games of August 18 refused 99 such purchases, and
    /// this function followed them until then. (The whole bonus can be off: it
    /// was in one December game from turn 102.)
    fn takes_faith_for_building(&self, building: Name, spec: &BuildingSpec) -> bool {
        let (game, buyer) = (self.buyer.game, self.buyer);
        match family_of(game, spec).as_str() {
            "city_center" | "encampment" => buyer.is_suzerain_of(&buyer.valletta, "Valletta"),
            "commercial_hub" => game.buys_commercial_buildings_with_faith(buyer.pid),
            "campus" | "theater_square" => {
                self.has_jesuit_education()
                    || (building == crate::name!("archaeological_museum")
                        && Game::aksumite_museums(buyer.player))
            }
            _ => false,
        }
    }

    /// Jesuit Education, from the city's religion or, in India, from any with a follower
    /// there.
    fn has_jesuit_education(&self) -> bool {
        let game = self.buyer.game;
        *self.has_jesuit_education.get_or_init(|| {
            let effect = crate::name!("faith_purchase_science_culture_buildings");
            game.city_religion(self.city)
                .is_some_and(|religion| game.religion_belief_effect(religion, effect) > 0.0)
                || game.minority_follower_belief_effect(self.city, effect) > 0.0
        })
    }

    fn model_building_price(&self, building: Name, spec: &BuildingSpec, currency: Currency) -> f64 {
        let (game, buyer) = (self.buyer.game, self.buyer);
        let item = Item::Building { building };
        // Theocracy's 15% covers buildings as well: 190 Faith for a Mosque
        // becomes 160 and 80 for a Water Mill 65, rounded down to a five.
        let mut discount = self.district_discount() + buyer.government_discount(currency);
        // Walls take a further 50% off, on top of a government's percentage and
        // not after it (`MINOR_CIV_VALLETTA_PURCHASE_CHEAPER_*_BONUS`): 40 Faith
        // for Walls of 40 Production, and 25 under Theocracy.
        if matches!(
            building.as_str(),
            "walls" | "medieval_walls" | "renaissance_walls"
        ) {
            discount += 50.0;
        }
        // A Flood Barrier grows dearer to build with every tile it guards, and
        // is sold at the price of one.
        let basis = if spec.effects.contains_key("cost_per_coastal_lowland") {
            game.game_speed.scale(game.base_item_cost(&item))
        } else {
            game.building_price_basis(buyer.pid, self.cid, &item)
        };
        let mut price =
            basis * currency.per_production() * (1.0 - discount.clamp(0.0, 100.0) / 100.0);
        if spec.worship_belief.is_some() {
            price *= game.worship_price_left(game.city_religion(self.city));
        }
        Game::round_purchase_cost(price)
    }

    /// Every building the city sells for `currency` that its owner can pay for, in the
    /// ruleset's order.
    pub(in crate::game::actions) fn add_buildings(
        &self,
        currency: Currency,
        purchases: &mut Vec<Action>,
    ) {
        for &building in self.buyer.game.rules.buildings.keys() {
            let price = self.building_price(building, currency);
            if price.is_some_and(|price| self.is_affordable(price, currency)) {
                purchases.push(Action::BuyBuilding {
                    city: self.cid,
                    building,
                    currency: currency.name().to_string(),
                });
            }
        }
    }
}
