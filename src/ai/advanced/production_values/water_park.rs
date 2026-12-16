//! Use an idle amenity reservation for one coastal chain. The Aquarium and
//! Zoo have separate regional effects. Measure reach from the actual district
//! tile, including the replacement in Brazil, before committing the slot.

use super::*;

impl AdvancedAi {
    /// Set aside wartime queues and stop investing before a visible finish.
    fn coastal_investment_turns(&self, g: &Game, pid: usize) -> Option<f64> {
        let mut left = if g.max_turns == 0 {
            f64::INFINITY
        } else {
            f64::from(g.max_turns.saturating_sub(g.turn))
        };
        for player in &g.players {
            if !player.alive || player.is_minor || player.is_barbarian {
                continue;
            }
            if player.id != pid {
                if !g.has_met(pid, player.id) || g.same_team(pid, player.id) {
                    continue;
                }
                if g.is_at_war(pid, player.id) {
                    return None;
                }
            }
            for turns in [
                Self::endgame_science_turns(g, player.id),
                Self::science_expedition_clock(g, player.id),
                self.projected_culture_finish(g, player.id),
            ]
            .into_iter()
            .flatten()
            {
                left = left.min(turns);
            }
        }
        Some(left)
    }

    pub(super) fn coastal_amenity_stage(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        shortfalls: &[(u32, i64)],
    ) -> Option<(u32, Item)> {
        if !self.amenity_district_path
            || !g.players[pid]
                .civics
                .contains(&crate::name!("natural_history"))
            || shortfalls.iter().filter(|(_, need)| *need > 0).count() < 3
        {
            return None;
        }
        let left = self.coastal_investment_turns(g, pid)?;
        let chain_budget = g.game_speed.scale(50.0);
        if left <= chain_budget {
            return None;
        }
        let park = crate::name!("water_park");
        let wheel = crate::name!("ferris_wheel");
        let aquarium = crate::name!("aquarium");
        let mut host = None;
        for &(cid, _) in shortfalls {
            let city = &g.cities[&cid];
            // A placement leaves the queue before the district is complete.
            // Its own finish pass can resume it, so do not open a second Park.
            if city.owned_tiles.iter().any(|&pos| {
                g.map
                    .get(pos)
                    .and_then(|tile| tile.district_foundation.as_ref())
                    .is_some_and(|site| g.district_family(site.district) == park)
            }) {
                return None;
            }
            if city.queue.iter().any(|item| match item {
                Item::District { district, .. } => g.district_family(district) == park,
                Item::Building { building } => *building == wheel || *building == aquarium,
                _ => false,
            }) {
                return None;
            }
            if let Some(pos) = g.city_district_family_position(city, park) {
                if host.is_some() || city.buildings.contains(&aquarium) {
                    return None;
                }
                host = Some((cid, pos));
            }
        }
        let mut best = None;
        for &(cid, need) in shortfalls {
            let city = &g.cities[&cid];
            if !city.queue.is_empty()
                || host.is_some_and(|(id, _)| id != cid)
                || (host.is_none() && need == 0)
                || plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || g.city_specialty_district_count(city) == 0
                || g.city_has_district_family(city, crate::name!("spaceport"))
                || city.owned_tiles.iter().any(|&pos| {
                    g.map
                        .get(pos)
                        .is_some_and(|tile| tile.district_foundation.is_some())
                })
            {
                continue;
            }
            let menu = g.producible_items(pid, cid);
            if menu.iter().any(|item| match item {
                Item::Building { building } => *building == crate::name!("research_lab"),
                Item::District { district, .. } => g.district_family(district) == "spaceport",
                _ => false,
            }) {
                continue;
            }
            for item in menu {
                let (pos, later): (_, &[Name]) = match (&item, host) {
                    (Item::District { district, pos }, None)
                        if g.district_family(district) == park =>
                    {
                        (*pos, &[wheel, aquarium])
                    }
                    (Item::Building { building }, Some((_, pos))) if *building == wheel => {
                        (pos, &[aquarium])
                    }
                    (Item::Building { building }, Some((_, pos))) if *building == aquarium => {
                        (pos, &[])
                    }
                    _ => continue,
                };
                let reached = if host.is_some() {
                    g.short_cities_reached_by_regional_amenity(city, aquarium, shortfalls)
                } else {
                    let radius = g.rules.buildings[aquarium].regional_range;
                    shortfalls
                        .iter()
                        .filter(|&&(other, gap)| {
                            other != cid && gap > 0 && g.wdist(pos, g.cities[&other].pos) <= radius
                        })
                        .count()
                };
                if reached < 2 {
                    continue;
                }
                let production = g.city_yields(cid).production.max(1.0);
                let eta = match g.host_production_turns(cid, &item) {
                    Some(t) if t.is_finite() && t > 0.0 => t.ceil(),
                    None if !g.host_buildable.contains_key(&cid) => {
                        (g.item_remaining_cost_for_city(pid, cid, &item) / production).ceil()
                    }
                    _ => continue,
                };
                let mut finish = eta;
                for &building in later {
                    let next = Item::Building { building };
                    finish += (g.item_cost_for_city(pid, cid, &next) / production).ceil();
                }
                // A late Aquarium cannot pay back three builds. In the T11
                // Science panel, short cities first saw a Park around t146.
                if (host.is_none() && eta > g.game_speed.scale(16.0))
                    || finish > chain_budget
                    || finish + chain_budget > left
                {
                    continue;
                }
                let rank = (reached, need, std::cmp::Reverse(finish as u32));
                if best.as_ref().is_none_or(|(old, _, _)| rank > *old) {
                    best = Some((rank, cid, item));
                }
            }
        }
        best.map(|(_, city, item)| (city, item))
    }
}

#[cfg(test)]
mod tests;
