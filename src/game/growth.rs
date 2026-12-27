//! Food becoming citizens, shared by turn processing and housing forecasts.

use super::{Game, Item, Yields};

impl Game {
    /// Citizen assignment and growth both read Housing and Amenities. Keep
    /// their answers together only until the city or its queue changes.
    pub(super) fn city_turn_yields(&self, pid: usize, cid: u32) -> (Yields, f64) {
        let _memo = self.query_memo();
        let city = &self.cities[&cid];
        let yields = self.city_yields(cid);
        let surplus = self.city_growth_surplus(
            pid,
            cid,
            yields.food,
            self.city_housing(city),
            self.city_amenity_surplus(city),
        );
        (yields, surplus)
    }

    /// What a city banks on the turn it finishes `item`, if that can change it: a Granary
    /// feeds and houses its city at once, as 785 of 841 logged ones did. `food` is what
    /// the citizens brought in before. They look for other work only once the city has
    /// grown, so a new specialist's place takes nobody from a Farm yet.
    pub(super) fn surplus_with_the_new(
        &self,
        pid: usize,
        cid: u32,
        item: &Item,
        food: f64,
    ) -> Option<f64> {
        let feeds = match item {
            Item::Building { building } => {
                let spec = &self.rules.buildings[building];
                spec.yields.food != 0.0 || spec.effects.keys().any(|key| key.contains("food"))
            }
            Item::Wonder { .. } => true,
            Item::District { .. } | Item::Repair { .. } => false,
            _ => return None,
        };
        let _memo = self.query_memo();
        let city = &self.cities[&cid];
        let food = if feeds {
            self.city_yields(cid).food
        } else {
            food
        };
        let (housing, amenities) = (self.city_housing(city), self.city_amenity_surplus(city));
        Some(self.city_growth_surplus(pid, cid, food, housing, amenities))
    }

    /// Bank Food once at the population that actually consumes it: a turn's
    /// surplus, or what a Builder harvested. A city can gain at most one citizen
    /// and keeps the rest, up to 1 less than the next one needs (`2e8118` in the
    /// shipped library).
    ///
    /// A city that cannot feed itself loses a citizen, and what is left of its
    /// bank. It then stands one deficit short of growing back, which is why
    /// live cities flip between two sizes for turns on end.
    pub(super) fn bank_city_food(&mut self, cid: u32, surplus: f64) {
        let need = self.growth_cost(self.cities[&cid].pop);
        let city = self.cities.get_mut(&cid).unwrap();
        city.food += surplus;
        if city.food >= need {
            city.food -= need;
            self.increase_city_population(cid, 1);
            let next = self.growth_cost(self.cities[&cid].pop);
            let city = self.cities.get_mut(&cid).unwrap();
            if city.food > next {
                city.food = next - 1.0;
            }
        } else if city.food < 0.0 {
            let left = city.pop - 1;
            if left > 0 {
                let need = self.growth_cost(left);
                let city = self.cities.get_mut(&cid).unwrap();
                city.pop = left;
                city.food = (need + surplus).max(0.0);
            } else {
                city.food = 0.0;
            }
        }
    }

    /// Food reaching this city's growth bank after consumption and modifiers.
    /// Callers may substitute planned housing while retaining the current
    /// yields and amenities. The turn loop uses its already memoized readings.
    /// Negative food remains starvation; growth modifiers only scale surplus.
    pub(crate) fn city_growth_surplus(
        &self,
        pid: usize,
        cid: u32,
        food: f64,
        housing: f64,
        amenities: i64,
    ) -> f64 {
        let mut growth_bonus = self.empire_wonder_effect(pid, crate::name!("empire_growth_pct"));
        growth_bonus += self.opening_era().growth;
        growth_bonus += self.governor_effect(pid, cid, crate::name!("growth_pct"));
        let colonial = self.policy_effect(pid, crate::name!("foreign_continent_growth_pct"));
        if colonial != 0.0 && self.is_colony_ground(pid, self.cities[&cid].pos) {
            growth_bonus += colonial;
        }
        growth_bonus += self.pantheon_effect(pid, crate::name!("growth_pct"));
        if self.grants_city_state_unique_bonus(pid, "Mitla")
            && self.city_has_active_district_family(&self.cities[&cid], crate::name!("campus"))
        {
            growth_bonus += 15.0;
        }
        growth_bonus += self
            .city_resource_industry_effects(&self.cities[&cid])
            .growth_pct;
        if self.congress_effect_active("migration_treaty", "A", &pid.to_string()) {
            growth_bonus += 20.0;
        } else if self.congress_effect_active("migration_treaty", "B", &pid.to_string()) {
            growth_bonus -= 20.0;
        }
        let city = &self.cities[&cid];
        let mut surplus = food - 2.0 * city.pop as f64;
        if surplus > 0.0 {
            let headroom = housing - city.pop as f64;
            let hf = Self::housing_growth_mult(headroom);
            let af = self
                .rules
                .parameters
                .happiness_at(amenities)
                .growth_multiplier();
            let lf = Self::loyalty_growth_mult(city.loyalty);
            // The host adds Happiness and city bonuses in 1/256 steps.
            // At -15% with Fertility Rites, GetOverallGrowthModifier
            // reads (256 - 38 + 25) / 256 before Housing and Loyalty.
            // A -100% Happiness penalty can still leave a positive bonus.
            const SCALE: f64 = 256.0;
            let happiness = ((af - 1.0) * SCALE).trunc();
            let bonuses = (growth_bonus * SCALE / 100.0).trunc();
            let rate = (SCALE + happiness + bonuses).max(0.0);
            let housed = (rate * hf).floor();
            let effective = (housed * lf).floor();
            surplus = (surplus * effective).floor() / SCALE;
        }
        surplus
    }
}

#[cfg(test)]
mod settler_tests;
#[cfg(test)]
mod tests;
