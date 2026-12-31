//! What a trade is worth to each side of it, by how much they need the goods, and the price the two settle on.
//!
//! Until 2026-12-30 a good had one price whoever wanted it. Silk was worth 135
//! Gold and ten a city to an empire whose cities were Ecstatic already, and ten
//! Iron some 290 to one with no unit to spend it on. And the computer player that
//! asked kept nearly all a trade gained: it moved the price to two Gold short of
//! what the other would bear (`deals-at-the-ceiling`). The owner wants both sides
//! to come away with a fair price that leans a little toward whoever can better do
//! without the trade, each playing for itself.
//!
//! What rivals pay in the real game says the same of the goods. A Luxury brings
//! 180 to 325 Gold over thirty turns, Favor 5.5 to 6.6 a point, and a strategic
//! resource either under one Gold a unit or well over ten: it goes by need.
//!
//! A board that mirrors a host keeps the older prices: the live seat's floors and
//! ceilings toward Civilization VI's own leaders were measured on them.

use super::*;

/// Gold in hand that one Gold a turn is worth over the thirty turns of a deal
/// (`Game::receive_items_value`).
const TURNLY: f64 = 25.0;
/// What a copy nobody at home needs may bring from somebody else.
pub(super) const SPARE_LUXURY: f64 = 8.0;
/// A unit of a strategic resource, to an empire that is short of it.
const NEEDED: f64 = 20.0;
/// What it costs an empire to let a unit go that it is short of: its army waits
/// until the unit is replaced.
const MISSED: f64 = 25.0;
/// A unit beyond what an empire will use.
const IDLE: f64 = 2.0;
/// Turns of income and fuel an empire looks ahead when it counts its stock.
const AHEAD: f64 = 10.0;
/// How far one buyer or seller more moves the price, as a share of the gain.
const RIVALRY: f64 = 0.05;
/// How far a side that has to have the trade gives way, as a share of the gain.
const PRESSED: f64 = 0.1;
/// A side that gets less of the gain than this share walks away.
pub(super) const LEAST_SHARE: f64 = 0.25;
/// Gold the rounding of a payment may take from a share.
const ROUNDING: f64 = 2.5;

/// Who else would sell, and who else would buy, in one round of quotes.
pub(in crate::game) struct Market {
    /// The player that asks.
    pub(in crate::game) viewer: usize,
    /// Each luxury and strategic resource, and how much of it every player holds.
    held: Vec<(Name, Vec<i32>)>,
}

impl Game {
    /// Whether two players of this board price goods by need and settle on a fair
    /// price: on every board but one that mirrors a host.
    pub(crate) fn settles_fair_prices(&self) -> bool {
        self.host_observed.is_empty()
    }

    /// What one more Luxury brings `pid` over a deal, or with `gained` false what
    /// one fewer takes: it goes to the cities with the fewest Amenities, and lifts
    /// or lowers each by one.
    pub(super) fn luxury_effect(&self, pid: usize, luxury: Name, gained: bool) -> f64 {
        if self.congress_effect_active("luxury_policy", "B", &luxury) {
            return 0.0;
        }
        let mut moods: Vec<(i64, u32)> = self
            .player_city_ids(pid)
            .into_iter()
            .map(|city| (self.city_amenity_surplus(&self.cities[&city]), city))
            .collect();
        moods.sort_unstable();
        let step = |surplus| if gained { surplus } else { surplus - 1 };
        moods
            .iter()
            .take(self.cities_a_luxury_serves(luxury))
            .map(|&(surplus, city)| self.amenity_effect(city, surplus, step(surplus)))
            .sum::<f64>()
            * TURNLY
    }

    /// What `city`, with `surplus` Amenities now, makes more a turn for the one
    /// that lifts it from `from`. Its needs grow while the deal runs, by one for
    /// every two citizens, so the step is taken as the mean of the next three. In
    /// the worst mood one Amenity changes nothing by itself, yet each is a step out:
    /// it counts as the step to the mood above.
    fn amenity_effect(&self, city: u32, surplus: i64, from: i64) -> f64 {
        let band = |surplus| self.rules.parameters.happiness_at(surplus);
        let yields = self.city_yields(city);
        let made = yields.production * 1.5
            + yields.gold
            + yields.science * 1.4
            + yields.culture * 1.4
            + yields.faith * 0.8;
        // The yields carry the mood the city is in.
        let made = made.max(0.0) / band(surplus).yield_multiplier().max(0.1);
        let eaten = 2.0 * f64::from(self.cities[&city].pop);
        let grows = (yields.food - eaten).max(0.0);
        let worth = |surplus| {
            let band = band(surplus);
            made * band.yield_multiplier() + grows * band.growth_multiplier()
        };
        let bands = &self.rules.parameters.happiness;
        let worst = bands.iter().filter_map(|band| band.from).min();
        let worst = worst.map_or(i64::MIN / 2, |from| from - 1);
        (0..3)
            .map(|later| (from - later).max(worst))
            .map(|from| worth(from + 1) - worth(from))
            .sum::<f64>()
            / 3.0
    }

    /// Units of `resource` that `pid` is short of, or below zero has to spare: what
    /// its next units cost and burn, with three of them in a war with a major
    /// civilization, and what its army and its power plants burn beyond its income.
    pub(super) fn strategic_shortage(&self, pid: usize, resource: Name) -> f64 {
        if self.units_need_no_resource(pid) {
            return -self.strategic_stockpile(pid, resource);
        }
        let shortage = || self.count_strategic_shortage(pid, resource);
        // A trace of what the policy cards are asked has to see every question.
        if self.query_memo.policy_reads_on.get() {
            return shortage();
        }
        self.memo.shortage.remembered((pid, resource), shortage)
    }

    fn count_strategic_shortage(&self, pid: usize, resource: Name) -> f64 {
        let mut unit = 0.0;
        for (kind, spec) in self.rules.units.iter() {
            if spec.requires_resource != Some(resource) {
                continue;
            }
            // Whether the player can build it is asked of a dearer one alone.
            let costs = self.unit_resource_base_cost(spec) + AHEAD * spec.resource_maintenance;
            if costs > unit
                && self.unlocked(pid, &spec.tech, &spec.civic)
                && !self.unit_is_obsolete(pid, *kind)
            {
                unit = costs;
            }
        }
        let units = if self.at_war_with_a_major(pid) {
            3.0
        } else {
            1.0
        };
        let fielded = self.player_unit_ids(pid);
        let fuel: f64 = fielded
            .iter()
            .map(|unit| &self.units[unit])
            .filter(|unit| !unit.free_upkeep)
            .map(|unit| &self.rules.units[unit.kind])
            .filter(|unit| unit.requires_resource == Some(resource))
            .map(|unit| unit.resource_maintenance)
            .sum();
        let burnt = fuel + self.plant_fuel_wanted(pid, resource)
            - self.strategic_resource_rate(pid, resource.as_str());
        unit * units + burnt * AHEAD - self.strategic_stockpile(pid, resource)
    }

    /// What `amount` more of a strategic `resource` is worth to `pid`. What its
    /// stockpile has no room for is lost at the end of the turn.
    pub(super) fn strategic_gain(&self, pid: usize, resource: Name, amount: f64) -> f64 {
        let room = self.strategic_stockpile_capacity(pid) - self.strategic_stockpile(pid, resource);
        let kept = amount.min(room.max(0.0));
        let needed = self.strategic_shortage(pid, resource).clamp(0.0, kept);
        NEEDED * needed + IDLE * (kept - needed)
    }

    /// What it costs `pid` to let `amount` of a strategic `resource` go.
    pub(super) fn strategic_loss(&self, pid: usize, resource: Name, amount: f64) -> f64 {
        let spare = (-self.strategic_shortage(pid, resource)).clamp(0.0, amount);
        IDLE * spare + MISSED * (amount - spare)
    }

    /// Gold a point of Diplomatic Favor is worth to `pid`. The first points decide
    /// votes, and the next ones less and less; one who nears a Diplomatic Victory
    /// has a use for every point.
    pub(super) fn favor_by_need(&self, pid: usize) -> f64 {
        let player = &self.players[pid];
        let bank = player.diplomatic_favor.max(0.0);
        let race = if self.victory_lane_open("diplomatic") {
            0.35 * player.dvp.max(0) as f64
        } else {
            0.0
        };
        3.0 + 4.0 * 60.0 / (60.0 + bank) + race
    }

    /// How many times over `pid` wants its Favor paid by `other`: the points a
    /// rival near a Diplomatic Victory buys are spent on winning the game.
    pub(super) fn favor_wariness(&self, other: usize) -> f64 {
        if !self.victory_lane_open("diplomatic") {
            return 1.0;
        }
        let half_way = DIPLOMATIC_VICTORY_POINTS / 2;
        1.0 + (self.players[other].dvp - half_way).clamp(0, half_way) as f64
    }

    /// What every player holds of what `viewer` could trade.
    pub(in crate::game) fn market(
        &self,
        viewer: usize,
        resources: impl Iterator<Item = Name>,
    ) -> Market {
        let holdings: Vec<_> = self
            .players
            .iter()
            .map(|player| (player.alive && player.is_major()).then(|| self.holdings(player.id)))
            .collect();
        // One that does not trade holds nothing.
        let held = |resource: Name| {
            let held = holdings.iter();
            let held = held.map(|own| own.as_ref().map_or(0, |own| own.available(resource)));
            (resource, held.collect())
        };
        Market {
            viewer,
            held: resources.map(held).collect(),
        }
    }

    /// Where between what `seller` must have and what `buyer` would bear the price
    /// of `asset` settles: halfway, moved by who else would sell and who else would
    /// buy, and toward the side that has to have the trade.
    pub(in crate::game) fn sellers_share(
        &self,
        market: &Market,
        seller: usize,
        buyer: usize,
        asset: &DealItems,
    ) -> f64 {
        if !self.settles_fair_prices() {
            return 0.5;
        }
        let mut share = 0.5;
        if let Some((good, amount)) = asset.resources.iter().next() {
            let good = Name::new(good);
            let (sellers, buyers) = self.rivalry(market, seller, buyer, good, *amount);
            share += RIVALRY * (buyers.min(3) as f64 - sellers.min(3) as f64);
            if self.has_to_have(buyer, good) {
                share += PRESSED;
            }
        }
        if self.runs_out_of_gold(seller) {
            share -= PRESSED;
        }
        share.clamp(0.35, 0.65)
    }

    /// What `buyer` pays where `fair` is the price: all it can, when that is less, as
    /// long as it is no less than `least`. A seller would rather have what the buyer
    /// has than no trade, and the buyer who needs it most is often short of Gold.
    pub(in crate::game) fn price_within_means(&self, buyer: usize, fair: f64, least: f64) -> f64 {
        if !self.settles_fair_prices() {
            return fair;
        }
        let turnly = (self.available_deal_gpt(buyer).max(0.0) * 10.0).floor() / 10.0;
        let means = self.gold_to_spend(buyer).floor() + TURNLY * turnly;
        fair.min(means).max(least)
    }

    /// How many others would sell `buyer` as good a thing as `good`, and how many
    /// others would buy it of `seller`. Any Luxury an empire lacks is as good as
    /// another.
    fn rivalry(
        &self,
        market: &Market,
        seller: usize,
        buyer: usize,
        good: Name,
        amount: i32,
    ) -> (usize, usize) {
        let talks = |one: usize, other: usize| {
            one != other
                && self.players[other].alive
                && self.players[other].is_major()
                && self.has_met(one, other)
                && !self.is_at_war(one, other)
        };
        let luxury = self.is_luxury(good);
        let others = || (0..self.players.len()).filter(|&other| other != seller && other != buyer);
        let sells = |other: usize| {
            market.held.iter().any(|(kind, held)| {
                let as_good = *kind == good || luxury && self.is_luxury(*kind);
                as_good && held[other] > amount && (!luxury || held[buyer] == 0)
            })
        };
        let lacks = |other: usize| {
            let held = market.held.iter().find(|(kind, _)| *kind == good);
            held.is_some_and(|(_, held)| held[other] == 0)
        };
        let sellers = others().filter(|&other| talks(buyer, other) && sells(other));
        let buyers = others().filter(|&other| talks(seller, other) && lacks(other));
        (sellers.count(), buyers.count())
    }

    /// Whether `pid` can hardly do without `good`: a Luxury while a city lacks
    /// Amenities, a strategic resource it is short of in a war.
    fn has_to_have(&self, pid: usize, good: Name) -> bool {
        if self.is_luxury(good) {
            return self.short_of_amenities(pid);
        }
        self.at_war_with_a_major(pid) && self.strategic_shortage(pid, good) > 0.0
    }

    /// Whether a city of `pid` lacks Amenities.
    pub(super) fn short_of_amenities(&self, pid: usize) -> bool {
        let mut cities = self.player_city_ids(pid).into_iter();
        cities.any(|city| self.city_amenity_surplus(&self.cities[&city]) < 0)
    }

    /// Whether `pid`'s treasury is empty within ten turns as things stand.
    pub(super) fn runs_out_of_gold(&self, pid: usize) -> bool {
        let player = &self.players[pid];
        player.gold + AHEAD * player.gold_per_turn < 0.0
    }

    /// Whether neither of two computer players is fobbed off with a trifle of what
    /// the trade gains. A person decides for themselves, and a barter has no Gold to
    /// make it even with.
    pub(super) fn shares_the_gain(
        &self,
        from: usize,
        to: usize,
        offer: &DealItems,
        request: &DealItems,
        gains: (f64, f64),
    ) -> bool {
        let paid = |items: &DealItems| items.gold > 0.0 || items.gold_per_turn > 0.0;
        if !self.settles_fair_prices()
            || self.is_human_seat(from)
            || self.is_human_seat(to)
            || request.is_empty()
            || !(paid(offer) || paid(request))
        {
            return true;
        }
        gains.0.min(gains.1) + ROUNDING >= LEAST_SHARE * (gains.0 + gains.1)
    }
}

#[cfg(test)]
mod tests;
