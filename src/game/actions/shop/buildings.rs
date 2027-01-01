//! Buying buildings.
//!
//! A city sells no building that it could not build. In 989 games logged until December
//! 25, 2026, Civ sold one 80,049 times, 1,574 of them worship buildings for Faith, and the
//! city's build menu held it each time.
//!
//! Gold buys most of them ([`takes_gold`]). Faith buys worship buildings, and others where
//! something of its owner's or its religion's allows it
//! ([`Shop::takes_faith_for_building`]).

use super::*;
use crate::rules::BuildingSpec;

/// Whether the game sells the building for Gold in any city.
fn takes_gold(game: &Game, spec: &BuildingSpec) -> bool {
    let guards_the_coast = |effect: &f64| *effect > 0.0;
    // The nine worship buildings are the only ones the game sells for
    // Faith and not for Gold (`PurchaseYield="YIELD_FAITH"`).
    spec.worship_belief.is_none()
        // Walls, the Flood Barrier and the Government Plaza's have no
        // `PurchaseYield` at all.
        && !spec.is_wall()
        && !spec
            .effects
            .get("protect_coastal_lowlands")
            .is_some_and(guards_the_coast)
        && family_of(game, spec) != Some(crate::name!("government_plaza"))
}

/// The kind of district the building stands in.
fn family_of(game: &Game, spec: &BuildingSpec) -> Option<Name> {
    spec.district.map(|district| game.district_family(district))
}

impl Shop<'_, '_> {
    /// [`Game::building_purchase_cost`] in Gold, for a caller that asks one city about many
    /// buildings.
    pub(crate) fn gold_price_unless_ordered(&self, building: Name) -> Option<f64> {
        let is_ordered = (self.city.queue.iter()).any(
            |item| matches!(item, Item::Building { building: ordered } if *ordered == building),
        );
        if is_ordered {
            return None;
        }
        self.building_price(building, Currency::Gold)
    }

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
                let takes = match currency {
                    Currency::Gold => takes_gold(game, spec),
                    Currency::Faith => self.takes_faith_for_building(building, spec),
                };
                if !(takes && self.menu.offers(&item)) {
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

    /// Whether Faith buys the building where the city could build it.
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
        if spec.worship_belief.is_some() {
            return true;
        }
        let Some(family) = family_of(game, spec) else {
            return false;
        };
        if game.tibetan_faith_purchase(self.city, family) {
            return true;
        }
        match family.as_str() {
            "city_center" | "encampment" => buyer.is_suzerain_of(&buyer.valletta, "Valletta"),
            "commercial_hub" => game.buys_commercial_buildings_with_faith(buyer.pid),
            "harbor" => {
                game.base_ruleset.uses_bbg()
                    && game.led_by_default(buyer.pid, "Indonesia", "LEADER_GITARJA")
            }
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
                .filter(|_| !game.beliefs_wait(self.city))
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
        if game.base_ruleset.uses_bbg() {
            discount += game.governor_effect(
                buyer.pid,
                self.cid,
                crate::name!("building_purchase_discount_pct"),
            );
        }
        if spec.district == Some(crate::name!("holy_site"))
            && game.expanded_leader_is(buyer.pid, "LEADER_SUK_TRISONG_DETSEN")
            && self.city.districts.iter().any(|(&district, &pos)| {
                district == crate::name!("dzong")
                    && game.district_is_active(self.city, district, pos)
            })
        {
            discount += 10.0;
        }
        // Walls take a further 50% off, on top of a government's percentage and
        // not after it (`MINOR_CIV_VALLETTA_PURCHASE_CHEAPER_*_BONUS`): 40 Faith
        // for Walls of 40 Production, and 25 under Theocracy. The game names the three
        // buildings, and no log says whether the last one covers the Tsikhe.
        if matches!(
            building.as_str(),
            "walls" | "medieval_walls" | "renaissance_walls"
        ) {
            discount += 50.0;
        }
        // `BBG_PURCHASE_CHEAPER_BUILDING_*`, the league's Jesuit Education.
        if matches!(
            building.as_str(),
            "library"
                | "university"
                | "research_lab"
                | "amphitheater"
                | "art_museum"
                | "archaeological_museum"
                | "broadcast_center"
        ) {
            let effect = crate::name!("science_culture_building_discount_pct");
            discount += game.city_religion_belief_effect(self.city, effect);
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

    /// Only buildings named on the host menu can have a price. Without
    /// that menu the city sells only what it could build.
    fn building_candidates(&self) -> &[Name] {
        let game = self.buyer.game;
        self.building_candidates.get_or_init(|| {
            if let Some(names) = self.host_offers("building:") {
                names
                    .filter_map(|name| game.rules.buildings.get_key_value(name))
                    .map(|(&building, _)| building)
                    .collect()
            } else {
                self.menu.buildings().collect()
            }
        })
    }

    /// Every building the city sells for `currency` that its owner can pay for, in the
    /// ruleset's order.
    pub(in crate::game::actions) fn add_buildings(
        &self,
        currency: Currency,
        purchases: &mut Vec<Action>,
    ) {
        let sells = |&building: &Name| {
            let price = self.building_price(building, currency);
            price.is_some_and(|price| self.is_affordable(price, currency))
        };
        let buy = |building| Action::BuyBuilding {
            city: self.cid,
            building,
            currency: currency.name().to_string(),
        };
        // Faith buys few buildings, and most cities have none of those left. Without
        // the city's list at hand, ask that before what it could build.
        if currency == Currency::Faith
            && self.building_candidates.get().is_none()
            && self.host_offers("building:").is_none()
        {
            let few = (self.menu)
                .buildings_among(|building, spec| self.takes_faith_for_building(building, spec));
            purchases.extend(few.filter(sells).map(buy));
        } else {
            let listed = self.building_candidates().iter().copied();
            purchases.extend(listed.filter(sells).map(buy));
        }
    }
}
