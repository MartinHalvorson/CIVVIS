//! What a Trade Route pays the city that sends it.

use super::*;
use crate::game::trade_routes::TradingPostRouteCtx;
use std::cell::{Cell, OnceCell};

/// What a policy card can add to a route its player sends. Each is one effect in
/// `data/policies.json`.
#[derive(Clone, Copy)]
pub(super) enum RouteCard {
    Food,
    Production,
    Gold,
    Faith,
    DomesticFood,
    DomesticProduction,
    DomesticGold,
    SameContinentFood,
    SameContinentProduction,
    InternationalProduction,
    InternationalGold,
    InternationalScience,
    InternationalCulture,
    InternationalLuxuryGold,
    InternationalStrategicGold,
    CityStateFood,
    CityStateProduction,
    CityStateGold,
    CityStateScience,
    CityStateCulture,
    CityStateFaith,
    AlliedFood,
    AlliedProduction,
}

impl RouteCard {
    pub(super) const COUNT: usize = Self::AlliedProduction as usize + 1;

    /// Every one, in the order they are declared in.
    pub(super) const ALL: [Self; Self::COUNT] = [
        Self::Food,
        Self::Production,
        Self::Gold,
        Self::Faith,
        Self::DomesticFood,
        Self::DomesticProduction,
        Self::DomesticGold,
        Self::SameContinentFood,
        Self::SameContinentProduction,
        Self::InternationalProduction,
        Self::InternationalGold,
        Self::InternationalScience,
        Self::InternationalCulture,
        Self::InternationalLuxuryGold,
        Self::InternationalStrategicGold,
        Self::CityStateFood,
        Self::CityStateProduction,
        Self::CityStateGold,
        Self::CityStateScience,
        Self::CityStateCulture,
        Self::CityStateFaith,
        Self::AlliedFood,
        Self::AlliedProduction,
    ];

    pub(super) fn effect(self) -> Name {
        match self {
            Self::Food => crate::name!("trade_food"),
            Self::Production => crate::name!("trade_production"),
            Self::Gold => crate::name!("trade_gold"),
            Self::Faith => crate::name!("trade_faith"),
            Self::DomesticFood => crate::name!("domestic_trade_food"),
            Self::DomesticProduction => crate::name!("domestic_trade_production"),
            Self::DomesticGold => crate::name!("domestic_trade_gold"),
            Self::SameContinentFood => crate::name!("domestic_same_continent_trade_food"),
            Self::SameContinentProduction => {
                crate::name!("domestic_same_continent_trade_production")
            }
            Self::InternationalProduction => crate::name!("international_trade_production"),
            Self::InternationalGold => crate::name!("international_trade_gold"),
            Self::InternationalScience => crate::name!("international_trade_science"),
            Self::InternationalCulture => crate::name!("international_trade_culture"),
            Self::InternationalLuxuryGold => crate::name!("international_luxury_gold"),
            Self::InternationalStrategicGold => crate::name!("international_strategic_gold"),
            Self::CityStateFood => crate::name!("city_state_route_food"),
            Self::CityStateProduction => crate::name!("city_state_route_production"),
            Self::CityStateGold => crate::name!("city_state_route_gold"),
            Self::CityStateScience => crate::name!("city_state_route_science"),
            Self::CityStateCulture => crate::name!("city_state_route_culture"),
            Self::CityStateFaith => crate::name!("city_state_route_faith"),
            Self::AlliedFood => crate::name!("allied_suzerain_trade_food"),
            Self::AlliedProduction => crate::name!("allied_suzerain_trade_production"),
        }
    }
}

// The table of what each card adds is filled in the order of `ALL` and read by a card's number.
const _: () = {
    let mut number = 0;
    while number < RouteCard::COUNT {
        assert!(RouteCard::ALL[number] as usize == number);
        number += 1;
    }
};

/// A city as the sender of Trade Routes. What does not depend on where a route goes is worked
/// out once, for the first route that needs it.
///
/// Every amount here is a whole number of 256ths, which `f64` adds without rounding, so it does
/// not matter in which order they are added. The percentages come last, in
/// `with_leader_route_yields`.
struct RouteSender<'a> {
    game: &'a Game,
    city: &'a City,
    owner: usize,
    /// The city-states whose own bonus the owner has, as `CS_BONUS_*`.
    suzerain_of: u16,
    cards: [Cell<Option<f64>>; RouteCard::COUNT],
    posts: OnceCell<TradingPostRouteCtx>,
    government: OnceCell<crate::rules::GovEffects>,
    everywhere: OnceCell<Yields>,
    domestic_gold: OnceCell<f64>,
    abroad: OnceCell<Abroad>,
    to_city_states: OnceCell<Yields>,
}

/// What the sending city adds to each of its routes to another player.
struct Abroad {
    gold: f64,
    production: f64,
    gold_per_specialty_district: f64,
    gold_per_luxury: f64,
}

impl Game {
    /// What the trade routes `cid` sends pay it. `cs_mask` says which city-states' own
    /// bonuses its owner has, if that is known already.
    pub(in crate::game) fn add_trade_route_yields(
        &self,
        cid: u32,
        city: &City,
        ys: &mut Yields,
        cs_mask: Option<u16>,
    ) {
        let mut routes = self.routes.iter().filter(|r| r.origin == cid).peekable();
        if routes.peek().is_none() {
            return;
        }
        let sender = RouteSender::new(self, city, cs_mask);
        for dest in routes.filter_map(|route| self.cities.get(&route.dest)) {
            ys.add(sender.paid_for(dest));
        }
    }

    /// What this one route pays the city that sends it.
    pub(in crate::game) fn whole_route_yields(&self, route: &TradeRoute) -> Yields {
        match (self.cities.get(&route.origin), self.cities.get(&route.dest)) {
            (Some(origin), Some(dest)) => RouteSender::new(self, origin, None).paid_for(dest),
            _ => Yields::default(),
        }
    }

    /// What the player's cards add to a route, read off a table by [`RouteCard`]. `None` when
    /// something else may add to them, or when the reads are being written down.
    fn route_card_sums(&self, pid: usize) -> Option<[f64; RouteCard::COUNT]> {
        let player = &self.players[pid];
        if !player.attached_modifiers.is_empty() || self.query_memo.policy_reads_on.get() {
            return None;
        }
        let mut sums = [0.0; RouteCard::COUNT];
        let table = BuildingYieldTable::get(&self.rules);
        if player.anarchy_turns == 0 && table.policy_trade_bloom != 0 {
            for row in player
                .policies
                .iter()
                .filter_map(|&card| table.policy_trade_row(card))
            {
                for (sum, adds) in sums.iter_mut().zip(row) {
                    *sum += adds;
                }
            }
        }
        Some(sums)
    }
}

impl<'a> RouteSender<'a> {
    fn new(game: &'a Game, city: &'a City, cs_mask: Option<u16>) -> Self {
        let owner = city.owner;
        let wanted = CS_BONUS_CHINGUETTI | CS_BONUS_HUNZA | CS_BONUS_KUMASI | CS_BONUS_VENICE;
        let cards = match game.route_card_sums(owner) {
            Some(sums) => sums.map(|sum| Cell::new(Some(sum))),
            None => [const { Cell::new(None) }; RouteCard::COUNT],
        };
        Self {
            game,
            city,
            owner,
            suzerain_of: cs_mask.unwrap_or_else(|| game.city_yield_cs_bonus_mask(owner, wanted)),
            cards,
            posts: OnceCell::new(),
            government: OnceCell::new(),
            everywhere: OnceCell::new(),
            domestic_gold: OnceCell::new(),
            abroad: OnceCell::new(),
            to_city_states: OnceCell::new(),
        }
    }

    /// What a route to `dest` pays the city.
    fn paid_for(&self, dest: &City) -> Yields {
        let (game, owner) = (self.game, self.owner);
        // Trade Overview's CalculateOriginYields… already includes
        // every bonus, even from hidden districts (Ostia's +1 Science
        // from Stockholm, civvis-20260816T233226Z t177+).
        if let Some(observed) = game.observed_route_yields.get(&(self.city.id, dest.id)) {
            return *observed;
        }
        let domestic = dest.owner == owner;
        let mut route = game.trade_route_yields_for_city(owner, dest, domestic);
        let posts = self
            .posts
            .get_or_init(|| game.trading_post_route_ctx(owner));
        route.gold += game.trading_post_route_gold_with_ctx(owner, self.city, dest, *posts);
        if self.suzerain_of & CS_BONUS_HUNZA != 0 {
            route.gold += (game.wdist(self.city.pos, dest.pos) / 5) as f64;
        }
        route.add(*self.everywhere.get_or_init(|| self.adds_everywhere()));
        if domestic {
            self.add_domestic(dest, &mut route);
        } else {
            self.add_international(dest, &mut route);
        }
        self.add_sankore(dest, domestic, &mut route);
        if game.government_trade_partner(owner, dest.owner) {
            let government = self.government();
            route.food += government.allied_suzerain_trade_food;
            route.production += government.allied_suzerain_trade_production;
            route.gold += government.allied_suzerain_trade_gold;
            // Wisselbanken is Democracy's policy twin at half rate: it
            // ships the same eight rows, ORIGIN and DESTINATION halves
            // of _FOR_ALLY_ROUTE and _FOR_SUZERAIN_ROUTE. This is the
            // origin half, paid to the city sending the route.
            route.food += self.card(RouteCard::AlliedFood);
            route.production += self.card(RouteCard::AlliedProduction);
        }
        game.with_leader_route_yields(self.city, dest, route)
    }

    fn card(&self, card: RouteCard) -> f64 {
        let known = &self.cards[card as usize];
        known.get().unwrap_or_else(|| {
            let adds = self.game.policy_effect(self.owner, card.effect());
            known.set(Some(adds));
            adds
        })
    }

    fn government(&self) -> &crate::rules::GovEffects {
        self.government
            .get_or_init(|| self.game.gov_effects(self.owner))
    }

    /// How many tiles of `city` within `range` of its center have a resource of that class.
    fn resources(&self, city: &City, class: &str, range: i32) -> f64 {
        let game = self.game;
        let resources = city.owned_tiles.iter().filter(|&&position| {
            let resource = game.map.get(position).and_then(|tile| tile.resource);
            resource.is_some_and(|resource| game.rules.resources[resource].class == class)
                && game.wdist(city.pos, position) <= range
        });
        resources.count() as f64
    }

    fn adds_everywhere(&self) -> Yields {
        let (game, city) = (self.game, self.city);
        let mut adds = Yields {
            food: self.card(RouteCard::Food) + self.government().trade_food,
            production: self.card(RouteCard::Production) + self.government().trade_production,
            gold: self.card(RouteCard::Gold),
            faith: self.card(RouteCard::Faith),
            ..Yields::default()
        };
        if self.suzerain_of & CS_BONUS_CHINGUETTI != 0 {
            let founded = game.players[self.owner].religion.as_deref();
            if let Some(religion) = founded.or_else(|| game.city_religion(city)) {
                adds.faith += game.religious_followers_in_city(city, religion);
            }
        }
        let great_zimbabwe = crate::name!("great_zimbabwe");
        if city.wonder_works(&great_zimbabwe) {
            let effects = &game.rules.wonders[great_zimbabwe].effects;
            let of = |effect| effects.get_name(effect).unwrap_or(0.0);
            let range = of(crate::name!("origin_route_bonus_resource_range")) as i32;
            adds.gold += of(crate::name!("origin_route_bonus_resource_gold"))
                * self.resources(city, "bonus", range);
        }
        adds
    }

    fn add_domestic(&self, dest: &City, route: &mut Yields) {
        let (game, city) = (self.game, self.city);
        route.food += self.card(RouteCard::DomesticFood);
        route.production += self.card(RouteCard::DomesticProduction);
        route.gold += self.card(RouteCard::DomesticGold);
        // Isolationism's rows carry `Intercontinental=0`: only a
        // domestic route that stays on one continent pays them.
        if game.same_continent(city.pos, dest.pos) {
            route.food += self.card(RouteCard::SameContinentFood);
            route.production += self.card(RouteCard::SameContinentProduction);
        }
        let from_buildings =
            || game.city_building_effect(city, crate::name!("domestic_route_gold"));
        route.gold += self.domestic_gold.get_or_init(from_buildings);
    }

    fn add_international(&self, dest: &City, route: &mut Yields) {
        let (game, owner) = (self.game, self.owner);
        let abroad = self.abroad.get_or_init(|| self.adds_abroad());
        route.gold += game.route_way_gold(self.city.id, dest);
        route.gold += abroad.gold;
        route.production += abroad.production;
        // E-Commerce pays only on international routes.
        route.gold += self.card(RouteCard::InternationalGold);
        route.production += self.card(RouteCard::InternationalProduction);
        route.culture += self.card(RouteCard::InternationalCulture);
        route.science += self.card(RouteCard::InternationalScience);
        // Market Economy's Gold is not a flat amount: it ships as
        // PER_DESTINATION_LUXURY_RESOURCE and
        // PER_DESTINATION_STRATEGIC_RESOURCE, one Gold each, so it
        // is worth what the far city actually owns.
        let mut per_luxury = self.card(RouteCard::InternationalLuxuryGold) + abroad.gold_per_luxury;
        if self.suzerain_of & CS_BONUS_VENICE != 0 {
            per_luxury += 1.0;
        }
        if per_luxury != 0.0 {
            route.gold += per_luxury * self.resources(dest, "luxury", i32::MAX);
        }
        let per_strategic = self.card(RouteCard::InternationalStrategicGold);
        if per_strategic != 0.0 {
            route.gold += per_strategic * self.resources(dest, "strategic", i32::MAX);
        }
        if abroad.gold_per_specialty_district != 0.0 {
            let districts = game.city_specialty_district_count(dest) as f64;
            route.gold += abroad.gold_per_specialty_district * districts;
        }
        if let Some(alliance) = game.alliance_with(owner, dest.owner) {
            match alliance.kind.as_str() {
                "research" => route.science += 2.0,
                "cultural" => route.culture += 2.0,
                "economic" => route.gold += 4.0,
                "religious" => route.faith += 2.0,
                _ => {}
            }
        }
        route.production += game.emergency_route_production(owner, dest.owner);
        if game.players[dest.owner].is_city_state() {
            route.add(
                *self
                    .to_city_states
                    .get_or_init(|| self.adds_to_city_states()),
            );
        }
    }

    fn adds_abroad(&self) -> Abroad {
        let (game, city) = (self.game, self.city);
        let torre_de_belem = crate::name!("torre_de_belem");
        let gold_per_luxury = if city.wonder_works(&torre_de_belem) {
            let effects = &game.rules.wonders[torre_de_belem].effects;
            effects
                .get_name(crate::name!("origin_international_luxury_gold"))
                .unwrap_or(0.0)
        } else {
            0.0
        };
        // Reform the Coinage's Golden Age half is
        // `COMMEMORATION_ECONOMIC_GA_TRADE_ROUTE_YIELDS`: +3 Gold PER
        // SPECIALTY DISTRICT in the destination, international routes
        // only — not a flat 3 on every route.
        let reformed = game.dedication_active(self.owner, "reform_the_coinage");
        Abroad {
            gold: game.trading_dome_origin_route_gold_for_city(city)
                + game.origin_land_route_gold(city)
                + self.religious_community_gold(),
            production: game
                .city_building_effect(city, crate::name!("international_route_production")),
            gold_per_specialty_district: if reformed { 3.0 } else { 0.0 },
            gold_per_luxury,
        }
    }

    /// Religious Community: Gold for the city's Holy Site and for each building in it.
    fn religious_community_gold(&self) -> f64 {
        let (game, city) = (self.game, self.city);
        let holy_site = crate::name!("holy_site");
        if !game.city_has_active_district_family(city, holy_site) {
            return 0.0;
        }
        let each =
            game.city_religion_belief_effect(city, crate::name!("trade_gold_per_holy_building"));
        if each <= 0.0 {
            return 0.0;
        }
        let buildings = city.buildings.iter().filter(|building| {
            let district = game.rules.buildings[*building].district;
            district.is_some_and(|district| game.district_is_family(district, holy_site))
                && !city.pillaged_buildings.contains(*building)
                && game.building_district_is_active(city, building)
        });
        each * (1 + buildings.count()) as f64
    }

    fn adds_to_city_states(&self) -> Yields {
        let (game, city) = (self.game, self.city);
        let counters = &game.players[self.owner].counters;
        let emergency = counters.get("emergency_city_state_route_gold");
        let mut adds = Yields {
            food: self.card(RouteCard::CityStateFood),
            production: self.card(RouteCard::CityStateProduction),
            gold: self.card(RouteCard::CityStateGold) + emergency.copied().unwrap_or(0) as f64,
            science: self.card(RouteCard::CityStateScience),
            culture: self.card(RouteCard::CityStateCulture),
            faith: self.card(RouteCard::CityStateFaith),
        };
        if self.suzerain_of & CS_BONUS_KUMASI != 0 {
            let active = city.districts.iter().filter(|(district, position)| {
                game.rules.districts[**district].specialty
                    && game.district_is_active(city, district, **position)
            });
            let districts = active.count() as f64;
            adds.culture += 2.0 * districts;
            adds.gold += districts;
        }
        adds
    }

    fn add_sankore(&self, dest: &City, domestic: bool, route: &mut Yields) {
        let sankore = crate::name!("university_of_sankore");
        if !dest.wonder_works(&sankore) {
            return;
        }
        let effects = &self.game.rules.wonders[sankore].effects;
        let of = |effect| effects.get_name(effect).unwrap_or(0.0);
        if domestic {
            route.faith += of(crate::name!("domestic_route_city_faith"));
        } else {
            route.science += of(crate::name!("incoming_foreign_route_science"));
            route.gold += of(crate::name!("incoming_foreign_route_gold"));
        }
    }
}
