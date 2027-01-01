//! Buying units.
//!
//! A city sells for Gold what its build menu offers, and some of that for Faith too
//! ([`Shop::takes_faith_for_unit`]). Missionaries and their like, Warrior Monks, Rock Bands and
//! Naturalists are sold for Faith alone and never trained.

use super::*;

#[cfg(test)]
mod league_tests;

/// A unit that no city trains: Faith buys it, one at a time.
#[derive(Clone, Copy)]
enum FaithOnly {
    Preacher,
    WarriorMonk,
    /// A Rock Band or a Naturalist.
    Traveller,
}

impl FaithOnly {
    fn of(unit: Name, spec: &crate::rules::UnitSpec) -> Option<Self> {
        if spec.class == "religious" {
            Some(Self::Preacher)
        } else if unit == crate::name!("warrior_monk") {
            Some(Self::WarriorMonk)
        } else if unit == crate::name!("rock_band") || unit == crate::name!("naturalist") {
            Some(Self::Traveller)
        } else {
            None
        }
    }
}

fn is_land_soldier(spec: &crate::rules::UnitSpec) -> bool {
    spec.class == "military" && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
}

impl Shop<'_, '_> {
    /// What the city asks for the unit now, whether or not its owner has that much. `None`
    /// where it does not sell it for this currency.
    pub(in crate::game::actions) fn unit_price(
        &self,
        unit: Name,
        formation: u8,
        currency: Currency,
    ) -> Option<f64> {
        let game = self.buyer.game;
        let spec = game.rules.units.get_interned(unit)?;
        if formation > 2 || unit == crate::name!("spy") && !self.sells_spies(formation, currency) {
            return None;
        }
        // ★ The host's own answer first, for the standard formation the menu
        // prices (`StateCity::purchasable`). Corps and Army purchases are not
        // exported and keep the model's arithmetic below.
        let (item, host) = if formation == 0 {
            let item = Item::Unit { unit };
            let host = game.host_purchase_price(self.cid, &item, currency.name());
            (item, host)
        } else {
            (Item::Formation { unit, formation }, None)
        };
        let price = match host {
            Some(host) => host?,
            None => self
                .sells_unit(unit, spec, formation, currency)
                .then(|| self.model_unit_price(unit, spec, formation, currency))?,
        };
        (!game.purchase_is_blocked(self.cid, &item)).then_some(price)
    }

    /// A quick first question that settles most units: the largest formation the city may
    /// sell, `None` where it sells the unit in no form.
    fn largest_for_sale(&self, unit: Name) -> Option<u8> {
        // Neither the host's own menu nor Lahore asks what the player has researched.
        let sold_regardless =
            || !self.buyer.game.host_purchasable.is_empty() || unit == crate::name!("nihang");
        let trained = self.menu.largest_formation(unit);
        trained.or_else(|| sold_regardless().then_some(0))
    }

    fn sells_unit(
        &self,
        unit: Name,
        spec: &crate::rules::UnitSpec,
        formation: u8,
        currency: Currency,
    ) -> bool {
        let (game, buyer) = (self.buyer.game, self.buyer);
        let single_for_faith = currency == Currency::Faith && formation == 0;
        if let Some(kind) = FaithOnly::of(unit, spec) {
            return single_for_faith
                && game.unlocked(buyer.pid, &spec.tech, &spec.civic)
                && self.may_call(unit, kind, spec)
                && game.purchase_slot_open(self.city, unit);
        }
        if unit == crate::name!("nihang")
            && single_for_faith
            && buyer.is_suzerain_of(&buyer.lahore, "Lahore")
        {
            return game.purchase_slot_open(self.city, unit);
        }
        let item = match formation {
            0 => Item::Unit { unit },
            _ => Item::Formation { unit, formation },
        };
        (currency == Currency::Gold || self.takes_faith_for_unit(unit, spec))
            && self.menu.offers(&item)
            && game.purchase_slot_open(self.city, unit)
            // The menu lets a paused formation finish without asking for its citizen.
            && !(self.city.pop < 2 && game.unit_needs_two_citizens(unit))
    }

    /// Whether the city can call a unit that Faith alone buys.
    fn may_call(&self, unit: Name, kind: FaithOnly, spec: &crate::rules::UnitSpec) -> bool {
        let (game, buyer) = (self.buyer.game, self.buyer);
        let has_its_building = || {
            let has = |building| game.city_has_building_family(self.city, building);
            spec.requires_building.is_none_or(has)
                && (spec.requires_any_buildings.is_empty()
                    || spec.requires_any_buildings.iter().copied().any(has))
        };
        match kind {
            FaithOnly::Preacher => {
                self.preaches()
                    && has_its_building()
                    && (unit != crate::name!("inquisitor")
                        || buyer.player.counters.get("inquisition").copied() > Some(0))
            }
            // The city's religion sells them, whoever founded it; in India any religion with
            // a follower there does.
            FaithOnly::WarriorMonk => {
                let effect = crate::name!("warrior_monks_in_city");
                let religion = game.city_religion(self.city);
                let sold = religion.is_some_and(|it| game.religion_belief_effect(it, effect) > 0.0)
                    || game.minority_follower_belief_effect(self.city, effect) > 0.0;
                sold && has_its_building()
            }
            FaithOnly::Traveller => true,
        }
    }

    /// Whether the city has a Holy Site and a religion to preach there.
    fn preaches(&self) -> bool {
        let game = self.buyer.game;
        *self.preaches.get_or_init(|| {
            game.city_has_district_family(self.city, crate::name!("holy_site"))
                && game.city_religion(self.city).is_some()
        })
    }

    /// Whether Faith buys a unit that the city trains.
    fn takes_faith_for_unit(&self, unit: Name, spec: &crate::rules::UnitSpec) -> bool {
        // COMMEMORATION_INFRASTRUCTURE_GA_PURCHASE_CIVILIAN covers the
        // trainable CLASS_LANDCIVILIAN units. Only the Settler and Builder
        // receive the additional 30% discount.
        (matches!(
            unit.as_str(),
            "builder" | "settler" | "trader" | "archaeologist"
        ) && self.buyer.has_monumentality())
            || (spec.faith_purchasable && is_land_soldier(spec) && self.buyer.faith_buys_soldiers())
            || Game::exalted_goddess_naval(self.buyer.player, spec)
            || Game::aksumite_archaeologist(self.buyer.player, &unit)
            || unit == crate::name!("spy")
    }

    /// Nobody buys a Spy with Gold, and only Wu Zetian buys one with Faith.
    fn sells_spies(&self, formation: u8, currency: Currency) -> bool {
        currency == Currency::Faith
            && formation == 0
            && self.buyer.game.led_by_wu_zetian(self.buyer.pid)
    }

    fn model_unit_price(
        &self,
        unit: Name,
        spec: &crate::rules::UnitSpec,
        formation: u8,
        currency: Currency,
    ) -> f64 {
        let (game, buyer) = (self.buyer.game, self.buyer);
        let mut discount =
            self.district_discount() + game.unit_purchase_modifier_discount(self.city, &unit);
        discount += buyer.government_discount(currency);
        if game.base_ruleset.uses_bbg() && spec.class == "support" {
            discount += game.governor_effect(
                buyer.pid,
                self.cid,
                crate::name!("support_purchase_discount_pct"),
            );
        }
        if unit != crate::name!("rock_band") {
            discount -= buyer.card_surcharge();
        }
        match unit.as_str() {
            "missionary" => {
                discount +=
                    buyer.missionary_discount() + game.philip_missionary_discount(buyer.pid);
            }
            "apostle" => discount += buyer.missionary_discount(),
            "guru" => discount += buyer.guru_discount(),
            // Both are `MODIFIER_PLAYER_CITIES_ADJUST_UNIT_PURCHASE_COST`,
            // discounting both Gold and Faith purchases.
            "builder" if buyer.has_monumentality() => {
                discount += game
                    .rules
                    .abilities
                    .commemoration_infrastructure_builder_discount_modifier;
            }
            "settler" if buyer.has_monumentality() => {
                discount += game
                    .rules
                    .abilities
                    .commemoration_infrastructure_settler_discount_modifier;
            }
            _ => {}
        }
        if spec.class == "support" || is_land_soldier(spec) {
            discount += self.encampment_discount();
        }

        let base = game.item_cost_for(buyer.pid, &Item::Unit { unit });
        // Buying a formation pays for every constituent. Direct Production
        // instead uses the separate 150%/200% formation cost.
        let units = f64::from(formation + 1);
        let mut price =
            base * currency.per_production() * units * (1.0 - discount / 100.0).max(0.0);
        if Game::mercenary_companies_price(spec) {
            price *= buyer.mercenary_factor(currency);
        }
        // `GlobalParameters.PURCHASE_DIVISOR = 5`: the purchase menu rounds
        // every converted and discounted unit price down to a multiple of
        // five (e.g. Online Builders 100/105/115/120/130, Online Missionaries
        // 70/80/85, Online Slinger 65, Online Trader 47 Prod -> 185 Gold).
        Game::round_purchase_cost(price)
    }

    /// Ngazargamu: a share off land soldiers and support units for each Encampment building.
    fn encampment_discount(&self) -> f64 {
        let (game, buyer) = (self.buyer.game, self.buyer);
        *self.encampment_discount.get_or_init(|| {
            if !buyer.is_suzerain_of(&buyer.ngazargamu, "Ngazargamu") {
                return 0.0;
            }
            if game.base_ruleset.uses_bbg() {
                // The first tier is a single TEST_ANY over the Barracks,
                // Stable and both replacements, even after capture.
                let has = |family: Name| game.city_has_active_building_family(self.city, family);
                let lines = u8::from(has(crate::name!("barracks")) || has(crate::name!("stable")))
                    + u8::from(has(crate::name!("armory")))
                    + u8::from(has(crate::name!("military_academy")));
                return game
                    .rules
                    .abilities
                    .minor_civ_ngazargamu_armory_purchase_bonus
                    * f64::from(lines);
            }
            let in_an_encampment = |building: &Name| {
                game.rules.buildings[*building]
                    .district
                    .is_some_and(|district| {
                        game.district_is_family(district, crate::name!("encampment"))
                    })
            };
            let working = self.city.buildings.iter().filter(|building| {
                in_an_encampment(building)
                    && !self.city.pillaged_buildings.contains(*building)
                    && game.building_district_is_active(self.city, building)
            });
            game.rules
                .abilities
                .minor_civ_ngazargamu_armory_purchase_bonus
                * working.count() as f64
        })
    }

    /// The purchase of `unit`, where the city sells it, its owner has the price and the
    /// resource it takes, and there is room for it.
    /// `keep` shares the price with whoever asks next under the same [`QueryMemo`].
    pub(in crate::game::actions) fn unit_purchase(
        &self,
        unit: Name,
        formation: u8,
        currency: Currency,
        keep: bool,
    ) -> Option<Action> {
        let price = || self.unit_price(unit, formation, currency);
        let price = if keep {
            let key = (self.buyer.pid, self.cid, unit, formation, currency);
            self.buyer.game.memo.purchase_price.remembered(key, price)
        } else {
            price()
        };
        let game = self.buyer.game;
        let sold = self.is_affordable(price?, currency)
            && game.has_purchase_resource(self.cid, unit, formation)
            && game.has_room_for_purchase(self.cid, unit);
        sold.then(|| Action::Buy {
            city: self.cid,
            unit,
            formation,
            currency: currency.name().to_string(),
        })
    }

    /// Whether Faith may buy this soldier in some city, or a host's own menu has to say
    /// so. Few pass this.
    fn may_enlist_with_faith(&self, unit: Name, spec: &crate::rules::UnitSpec) -> bool {
        spec.class == "military" && self.may_take_faith(unit, spec)
    }

    /// Whether any city may sell the unit for Faith, or a host's own menu has to say so.
    /// Where this says no, [`Self::unit_price`] has no Faith price.
    fn may_take_faith(&self, unit: Name, spec: &crate::rules::UnitSpec) -> bool {
        FaithOnly::of(unit, spec).is_some()
            || self.takes_faith_for_unit(unit, spec)
            || unit == crate::name!("nihang")
            || !self.buyer.game.host_purchasable.is_empty()
    }

    /// The soldiers of [`Self::add_units`] that Faith buys.
    pub(in crate::game::actions) fn add_faith_soldiers(
        &self,
        keep: bool,
        purchases: &mut Vec<Action>,
    ) {
        self.add_units_among(
            &[Currency::Faith],
            keep,
            |unit, spec| self.may_enlist_with_faith(unit, spec),
            purchases,
        );
    }

    /// Every unit the city sells that its owner can pay for, in the ruleset's order, one
    /// size and one currency after another.
    pub(in crate::game::actions) fn add_units(&self, keep: bool, purchases: &mut Vec<Action>) {
        self.add_units_among(&Currency::ALL, keep, |_, _| true, purchases);
    }

    fn add_units_among(
        &self,
        currencies: &[Currency],
        keep: bool,
        wanted: impl Fn(Name, &crate::rules::UnitSpec) -> bool,
        purchases: &mut Vec<Action>,
    ) {
        // The host quotes single units only. Where the city can sell a
        // Corps, Army, Fleet or Armada we must still interleave them in
        // ruleset order, even for units whose single price is absent.
        if let Some(names) = self.host_offers("unit:") {
            if !self.menu.allows_formations() {
                let units = &self.buyer.game.rules.units;
                for (&unit, spec) in names.filter_map(|name| units.get_key_value(name)) {
                    if !wanted(unit, spec) {
                        continue;
                    }
                    for &currency in currencies {
                        purchases.extend(self.unit_purchase(unit, 0, currency, keep));
                    }
                }
                return;
            }
        }
        for (&unit, spec) in &self.buyer.game.rules.units {
            if !wanted(unit, spec) {
                continue;
            }
            let Some(largest) = self.largest_for_sale(unit) else {
                continue;
            };
            let takes_faith = self.may_take_faith(unit, spec);
            for formation in 0..=largest {
                for &currency in currencies {
                    if currency == Currency::Faith && !takes_faith {
                        continue;
                    }
                    purchases.extend(self.unit_purchase(unit, formation, currency, keep));
                }
            }
        }
    }
}
