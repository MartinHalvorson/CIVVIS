//! Build a minimal air capability without keeping a completed war appointment.

use super::*;

/// Minimum empire size at which a threatened frontier city no longer halts
/// air-readiness preparation in safe interior cities. Two-city survival crises
/// still keep every queue on immediate home defense.
const AIR_READINESS_INTERIOR_MIN_CITIES: usize = 3;

impl AdvancedAi {
    fn city_safe_for_air_readiness(&self, g: &Game, pid: usize, cid: u32) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return false;
        }
        let visible = g.player_vision_frame(pid);
        let hostiles = Self::visible_hostile_strengths(g, pid, &visible);
        Self::city_pressure_from_hostiles(g, pid, cid, &hostiles) <= 0.0
    }

    pub(super) fn domination_air_readiness_active(&self, g: &Game, pid: usize) -> bool {
        let cities = g.player_city_ids(pid);
        self.air_surge_enabled()
            && self.active_victory_target(g) == Some(VictoryTarget::Domination)
            && g.players[pid]
                .techs
                .contains(&crate::name!("industrialization"))
            && cities.len() >= 2
            && g.turn
                .saturating_add(g.standard_duration(AIR_SURGE_ENDGAME_RESERVE))
                < g.max_turns
            && Self::air_surge_bomber(g, pid).is_some()
            && g.player_unit_ids(pid)
                .into_iter()
                .filter(|uid| g.rules.units[g.units[uid].kind].promotion_class == "air_bomber")
                .count()
                < self.decisive_air_wing_bombers(g, pid)
            // Last: it prices every city's pressure, and every gate above is
            // a read that usually settles the answer first. A larger empire
            // with at least one unpressed interior city keeps arming its wing
            // instead of letting a single frontier threat freeze all cities.
            && match self.threatened_city(g, pid) {
                None => true,
                Some(threatened) => {
                    cities.len() >= AIR_READINESS_INTERIOR_MIN_CITIES
                        && cities
                            .into_iter()
                            .any(|cid| cid != threatened && self.city_safe_for_air_readiness(g, pid, cid))
                }
            }
    }

    /// Count all bomber generations, including pending orders, so a Jet Bomber
    /// fulfils the same preparation contract as its obsolete predecessor.
    pub(super) fn domination_air_readiness_counts(g: &Game, pid: usize) -> (usize, usize) {
        let mut fields = 0;
        let mut bombers = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.rules.units[g.units[uid].kind].promotion_class == "air_bomber")
            .count();
        // One answer for the whole empire: finding the Bomber walks the
        // unit catalog, and asking once per city made this count the
        // costliest part of pricing every purchase for a seat with Flight.
        let field = Self::air_surge_field(g, pid);
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            fields += usize::from(field.is_some_and(|field| {
                g.city_has_district_family(city, field) || city.queue.iter().any(|item| {
                    matches!(item, Item::District { district, .. } if g.district_family(*district) == field)
                })
            }));
            bombers += city
                .queue
                .iter()
                .filter(|item| {
                    matches!(item, Item::Unit { unit } | Item::Formation { unit, .. }
                    if g.rules.units[*unit].promotion_class == "air_bomber")
                })
                .count();
        }
        (fields, bombers)
    }

    pub(super) fn domination_air_readiness_value(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        turns: f64,
    ) -> Option<f64> {
        // Most menu entries cannot affect this contract. Avoid re-reading
        // empire readiness for every ordinary building, project and land unit.
        let relevant = match item {
            Item::District { district, .. } => g.rules.districts[district].specialty,
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                g.rules.units[*unit].promotion_class == "air_bomber"
            }
            _ => false,
        };
        if !relevant || !self.domination_air_readiness_active(g, pid) {
            return None;
        }
        if self.threatened_city(g, pid).is_some() && !self.city_safe_for_air_readiness(g, pid, cid)
        {
            return None;
        }
        if self.air_surge_reserves_field_slot(g, pid, cid, item) {
            return Some(-10_000.0);
        }
        let (fields, mut bombers) = Self::domination_air_readiness_counts(g, pid);
        let committed = g.cities[&cid].queue.first() == Some(item);
        match item {
            Item::District { district, .. }
                if Self::air_surge_field(g, pid)
                    .is_some_and(|field| g.district_family(*district) == field) =>
            {
                (fields == 0 || (fields == 1 && committed))
                    .then_some(AIR_SURGE_AERODROME_VALUE - turns * 8.0)
            }
            Item::Unit { unit } | Item::Formation { unit, .. }
                if g.rules.units[*unit].promotion_class == "air_bomber" =>
            {
                if committed {
                    bombers = bombers.saturating_sub(1);
                }
                let upkeep = g.rules.units[*unit].maintenance;
                let deficit = (upkeep - g.players[pid].gold_per_turn).max(0.0);
                (bombers < self.decisive_air_wing_bombers(g, pid)
                    && self.air_surge_metal_ready(g, pid)
                    && g.players[pid].gold >= 40.0 + deficit * 6.0)
                    .then_some(AIR_SURGE_BOMBER_VALUE - turns * 8.0)
            }
            _ => None,
        }
    }

    pub(super) fn domination_air_readiness_production(
        &mut self,
        g: &mut Game,
        pid: usize,
        confirmed_defense_city: Option<u32>,
    ) -> bool {
        // Only an idle city is asked.
        let is_idle = |cid: u32| g.cities[&cid].queue.is_empty();
        if !g.player_city_ids(pid).into_iter().any(is_idle)
            || !self.domination_air_readiness_active(g, pid)
        {
            return false;
        }
        let threatened = self.threatened_city(g, pid);
        let field = Self::air_surge_field(g, pid);
        let mut best: Option<(f64, u32, Item)> = None;
        for cid in g.player_city_ids(pid) {
            if confirmed_defense_city == Some(cid)
                || threatened == Some(cid)
                || (threatened.is_some() && !self.city_safe_for_air_readiness(g, pid, cid))
                || !is_idle(cid)
            {
                continue;
            }
            for item in g.producible_items(pid, cid) {
                let package_item = match &item {
                    Item::District { district, .. } => {
                        field.is_some_and(|field| g.district_family(*district) == field)
                    }
                    Item::Unit { unit } | Item::Formation { unit, .. } => {
                        g.rules.units[*unit].promotion_class == "air_bomber"
                    }
                    _ => false,
                };
                if !package_item {
                    continue;
                }
                let turns = g.item_remaining_cost_for_city(pid, cid, &item)
                    / (g.city_production_for_item(cid, &item)
                        * g.item_prod_mult(pid, cid, Some(&item)))
                    .max(0.1);
                let Some(value) = self.domination_air_readiness_value(g, pid, cid, &item, turns)
                else {
                    continue;
                };
                if value <= 0.0 || turns > g.max_turns.saturating_sub(g.turn) as f64 {
                    continue;
                }
                if best
                    .as_ref()
                    .is_none_or(|(old, city, _)| value > *old || (value == *old && cid < *city))
                {
                    best = Some((value, cid, item));
                }
            }
        }
        let Some((_, city, item)) = best else {
            return false;
        };
        if g.apply(
            pid,
            &Action::Produce {
                city,
                item: item.clone(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Military, Decision,
            "{} starts {} for Domination air readiness", g.cities[&city].name, Self::plain_item(&item);
            "prepare a base and a small bomber force independently of the current war appointment");
        true
    }
}

#[cfg(test)]
mod tests;
