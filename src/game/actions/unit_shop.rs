//! Buying units: which ones a city sells, for which currency, and at what price.
//!
//! A city sells for Gold what its build [`Menu`] offers, and some of that for Faith too
//! ([`UnitShop::takes_faith_for`]). Missionaries and their like, Warrior Monks, Rock Bands
//! and Naturalists are sold for Faith alone and never trained. On a live board the game's
//! own purchase menu answers first.
//!
//! [`UnitShop::price`] is the only place that knows all this. The list of purchases and a
//! question about one unit both ask it.

use super::*;
use crate::game::city::Menu;
use std::cell::OnceCell;

/// What one player brings to every purchase, each worked out when a price first needs it.
pub(super) struct Buyer<'a> {
    game: &'a Game,
    pid: usize,
    player: &'a Player,
    monumentality: OnceCell<bool>,
    faith_buys_soldiers: OnceCell<bool>,
    warrior_monks: OnceCell<bool>,
    lahore: OnceCell<bool>,
    ngazargamu: OnceCell<bool>,
    government_discounts: OnceCell<[f64; 2]>,
    card_surcharge: OnceCell<f64>,
    missionary_discount: OnceCell<f64>,
    guru_discount: OnceCell<f64>,
    mercenary_factors: OnceCell<[f64; 2]>,
}

/// One city selling to its owner.
pub(super) struct UnitShop<'a, 'b> {
    buyer: &'b Buyer<'a>,
    cid: u32,
    city: &'a City,
    menu: Menu<'a>,
    preaches: OnceCell<bool>,
    district_discount: OnceCell<f64>,
    encampment_discount: OnceCell<f64>,
}

/// What a unit is paid with.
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

    fn held_by(self, player: &Player) -> f64 {
        match self {
            Self::Gold => player.gold,
            Self::Faith => player.faith,
        }
    }
}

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
                let voted = |outcome: &str| {
                    self.game.congress_effect_active(
                        "mercenary_companies",
                        outcome,
                        currency.name(),
                    )
                };
                if voted("A") {
                    2.0
                } else if voted("B") {
                    0.5
                } else {
                    1.0
                }
            })
        })[currency as usize]
    }
}

impl<'a, 'b> UnitShop<'a, 'b> {
    /// `None` where the buyer does not own the city.
    pub(super) fn of(buyer: &'b Buyer<'a>, cid: u32) -> Option<Self> {
        let city = buyer.game.cities.get(&cid)?;
        (city.owner == buyer.pid).then(|| Self {
            buyer,
            cid,
            city,
            menu: Menu::of(buyer.game, buyer.pid, cid).for_sale(),
            preaches: OnceCell::new(),
            district_discount: OnceCell::new(),
            encampment_discount: OnceCell::new(),
        })
    }

    /// What the city asks for the unit now, whether or not its owner has that much. `None`
    /// where it does not sell it for this currency.
    pub(super) fn price(&self, unit: Name, formation: u8, currency: Currency) -> Option<f64> {
        let game = self.buyer.game;
        let spec = game.rules.units.get_interned(unit)?;
        if unit == crate::name!("spy") || formation > 2 {
            return None;
        }
        // ★ The host's own answer first, for the standard formation the menu
        // prices (`StateCity::purchasable`). Corps and Army purchases are not
        // exported and keep the model's arithmetic below.
        if formation == 0 {
            let plain = Item::Unit { unit };
            if let Some(host) = game.host_purchase_price(self.cid, &plain, currency.name()) {
                return host.filter(|_| !game.purchase_is_blocked(self.cid, &plain));
            }
        }
        self.sells(unit, spec, formation, currency)
            .then(|| self.model_price(unit, spec, formation, currency))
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

    fn sells(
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
            return true;
        }
        let item = match formation {
            0 => Item::Unit { unit },
            _ => Item::Formation { unit, formation },
        };
        (currency == Currency::Gold || self.takes_faith_for(unit, spec))
            && self.menu.offers(&item)
            && game.purchase_slot_open(self.city, unit)
            // The menu lets a paused formation finish without asking for its citizen.
            && !(self.city.pop < 2 && game.unit_needs_two_citizens(unit))
    }

    /// Whether the city can call a unit that Faith alone buys.
    fn may_call(&self, unit: Name, kind: FaithOnly, spec: &crate::rules::UnitSpec) -> bool {
        let (game, buyer) = (self.buyer.game, self.buyer);
        let has_its_building = || {
            spec.requires_building
                .is_none_or(|building| game.city_has_building_family(self.city, building))
        };
        match kind {
            FaithOnly::Preacher => {
                self.preaches()
                    && has_its_building()
                    && (unit != crate::name!("inquisitor")
                        || buyer.player.counters.get("inquisition").copied() > Some(0))
            }
            FaithOnly::WarriorMonk => buyer.has_warrior_monks() && has_its_building(),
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
    pub(super) fn takes_faith_for(&self, unit: Name, spec: &crate::rules::UnitSpec) -> bool {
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
    }

    fn model_price(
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
        if unit != crate::name!("rock_band") {
            discount -= buyer.card_surcharge();
        }
        match unit.as_str() {
            "missionary" | "apostle" => discount += buyer.missionary_discount(),
            "guru" => discount += buyer.guru_discount(),
            // `COMMEMORATION_INFRASTRUCTURE_BUILDER_DISCOUNT_MODIFIER` and
            // `COMMEMORATION_INFRASTRUCTURE_SETTLER_DISCOUNT_MODIFIER` use
            // `MODIFIER_PLAYER_CITIES_ADJUST_UNIT_PURCHASE_COST` (Amount = 30),
            // discounting both Gold and Faith purchases.
            "builder" | "settler" if buyer.has_monumentality() => discount += 30.0,
            _ => {}
        }
        if spec.class == "support" || is_land_soldier(spec) {
            discount += self.encampment_discount();
        }

        let base = game.item_cost_for(buyer.pid, &Item::Unit { unit });
        let multiplier = match currency {
            Currency::Gold => 4.0,
            Currency::Faith => 2.0,
        };
        // Buying a formation pays for every constituent. Direct Production
        // instead uses the separate 150%/200% formation cost.
        let units = f64::from(formation + 1);
        let mut price = base * multiplier * units * (1.0 - discount / 100.0).max(0.0);
        if Game::mercenary_companies_price(spec) {
            price *= buyer.mercenary_factor(currency);
        }
        // `GlobalParameters.PURCHASE_DIVISOR = 5`: the purchase menu rounds
        // every converted and discounted unit price down to a multiple of
        // five (e.g. Online Builders 100/105/115/120/130, Online Missionaries
        // 70/80/85, Online Slinger 65, Online Trader 47 Prod -> 185 Gold).
        Game::round_purchase_cost(price)
    }

    pub(super) fn district_discount(&self) -> f64 {
        *self.district_discount.get_or_init(|| {
            self.buyer
                .game
                .city_district_effect(self.city, "gold_faith_purchase_discount_pct")
        })
    }

    /// Ngazargamu: 20% off land soldiers and support units for each Encampment building.
    fn encampment_discount(&self) -> f64 {
        let (game, buyer) = (self.buyer.game, self.buyer);
        *self.encampment_discount.get_or_init(|| {
            if !buyer.is_suzerain_of(&buyer.ngazargamu, "Ngazargamu") {
                return 0.0;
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
            20.0 * working.count() as f64
        })
    }

    /// The purchase of `unit`, where the city sells it and its owner has the price.
    /// `keep` shares the price with whoever asks next under the same [`QueryMemo`].
    pub(super) fn purchase(
        &self,
        unit: Name,
        formation: u8,
        currency: Currency,
        keep: bool,
    ) -> Option<Action> {
        let price = || self.price(unit, formation, currency);
        let price = if keep {
            let key = (self.buyer.pid, self.cid, unit, formation, currency);
            remembered(&self.buyer.game.query_memo.purchase_price, key, price)
        } else {
            price()
        };
        (currency.held_by(self.buyer.player) + f64::EPSILON >= price?).then(|| Action::Buy {
            city: self.cid,
            unit,
            formation,
            currency: currency.name().to_string(),
        })
    }

    /// Every unit the city sells that its owner can pay for, in the ruleset's order, one
    /// size and one currency after another.
    pub(super) fn add_purchases(&self, keep: bool, purchases: &mut Vec<Action>) {
        for &unit in self.buyer.game.rules.units.keys() {
            let Some(largest) = self.largest_for_sale(unit) else {
                continue;
            };
            for formation in 0..=largest {
                for currency in Currency::ALL {
                    purchases.extend(self.purchase(unit, formation, currency, keep));
                }
            }
        }
    }
}
