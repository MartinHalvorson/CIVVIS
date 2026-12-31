//! A native purchase request for Coal (and Oil post-Refining when Coal is
//! absent or depleted, or an Oil Power Plant is dark) when ready power would
//! serve research.
//! A reconstruction of native 20261102T165603Z found three unpowered Labs
//! in reach of a buildable plant. Native exports show zero fuel income/bank
//! and peaceful rivals offering Coal or Oil.
//! This opt-in names bounded stock purchases; it does not simulate a trade
//! or assert that the host accepted one. Strength needs native evaluation.

use super::*;

impl AdvancedAi {
    /// Requests that may take the regular purchase slot.
    pub fn science_power_fuel_wants(&self, g: &Game, pid: usize) -> Vec<GunResourceWant> {
        self.science_power_fuel_plan(g, pid).0
    }

    /// Ordinary requests and a lower priority Coal refill. Fuel that
    /// currently serves a city may be needed again next turn. When only
    /// that recurring load makes us short, leave other trades first.
    pub fn science_power_fuel_plan(
        &self,
        g: &Game,
        pid: usize,
    ) -> (Vec<GunResourceWant>, Option<GunResourceWant>) {
        if !self.science_power_buys_fuel
            || !g.victory_conditions.science
            || self.raced_target() != Some(VictoryTarget::Science)
            || g.players[pid].gold < 100.0
            || g.players[pid].gold_per_turn < 0.0
            || g.turn_limit()
                .is_some_and(|limit| limit.saturating_sub(g.turn) < 10)
            || self.threatened_city(g, pid).is_some()
        {
            return (Vec::new(), None);
        }
        let has_fuel = |fuel: &str| {
            g.strategic_resource_rate(pid, fuel) > 0.0
                || g.strategic_stockpile(pid, Name::new(fuel)) >= 10.0
        };
        let coal_absent = !has_fuel("coal");
        // An income is no supply while the plants burn more than it. Three Coal
        // a turn lit three Labs of the science seat of filmed Hot Seat game 5
        // and left four dark for sixty turns, beside 385 Gold.
        let (shortfall, recurring) =
            if !coal_absent && g.strategic_stockpile(pid, crate::name!("coal")) < 10.0 {
                coal_burn(g, pid)
            } else {
                (0.0, 0.0)
            };
        let income = g.strategic_resource_rate(pid, "coal").max(0.0);
        let coal_short = coal_absent || income < shortfall;
        let mut refill = None;
        let oil_absent = !has_fuel("oil");
        let has_refining = g.players[pid].techs.contains(&crate::name!("refining"));

        let dark_labs_in_reach = |city: &crate::game::City| {
            let origin = g
                .city_district_family_position(city, crate::name!("industrial_zone"))
                .unwrap_or(city.pos);
            g.cities
                .values()
                .filter(|other| {
                    other.owner == pid
                        && other.buildings.contains(&crate::name!("research_lab"))
                        && !other
                            .pillaged_buildings
                            .contains(&crate::name!("research_lab"))
                        && active_district(g, other, crate::name!("campus"))
                        && !g.city_is_powered(other)
                        && g.wdist(origin, other.pos) <= 6
                })
                .take(2)
                .count()
                >= 2
        };

        let coal_plant = Item::Building {
            building: crate::name!("coal_power_plant"),
        };
        let oil_plant = Item::Building {
            building: crate::name!("oil_power_plant"),
        };
        let mut wants = Vec::new();

        if (coal_short || income < recurring)
            && !self.diplomatic_lane_refuses_fossil_power("coal_power_plant")
        {
            let ready =
                g.cities
                    .values()
                    .filter(|city| city.owner == pid)
                    .any(|city| {
                        if city
                            .pillaged_buildings
                            .contains(&crate::name!("coal_power_plant"))
                            || !active_district(g, city, crate::name!("industrial_zone"))
                        {
                            return false;
                        }
                        // Another plant cannot use Coal. Never buy a conversion here.
                        if city.buildings.iter().any(|b| {
                            matches!(b.as_str(), "oil_power_plant" | "nuclear_power_plant")
                        }) {
                            return false;
                        }
                        let has_coal_plant =
                            city.buildings.contains(&crate::name!("coal_power_plant"));
                        if !has_coal_plant
                            && (!coal_absent || !g.can_produce(pid, city.id, &coal_plant))
                        {
                            return false;
                        }
                        if !has_coal_plant
                            && [
                                ("oil", "oil_power_plant"),
                                ("uranium", "nuclear_power_plant"),
                            ]
                            .into_iter()
                            .any(|(fuel, building)| {
                                has_fuel(fuel)
                                    && g.can_produce(
                                        pid,
                                        city.id,
                                        &Item::Building {
                                            building: Name::new(building),
                                        },
                                    )
                            })
                        {
                            return false;
                        }
                        dark_labs_in_reach(city)
                    });
            if ready {
                // This existing transport record is also used for non-gun material
                // buys. Only resource, amount and minimum enter this purchase.
                let coal = GunResourceWant {
                    resource: "RESOURCE_COAL".to_string(),
                    resource_id: "coal".to_string(),
                    amount: 20,
                    minimum: 10,
                    unit: "coal_power_plant".to_string(),
                    guns: 1,
                    hit: 0.0,
                    renewal: false,
                };
                if coal_short {
                    wants.push(coal);
                } else {
                    refill = Some(coal);
                }
            }
        }

        if has_refining
            && oil_absent
            && !self.diplomatic_lane_refuses_fossil_power("oil_power_plant")
        {
            let ready = g
                .cities
                .values()
                .filter(|city| city.owner == pid)
                .any(|city| {
                    if city
                        .pillaged_buildings
                        .contains(&crate::name!("oil_power_plant"))
                        || !active_district(g, city, crate::name!("industrial_zone"))
                    {
                        return false;
                    }
                    let has_oil_plant = city.buildings.contains(&crate::name!("oil_power_plant"));
                    if !has_oil_plant {
                        // Only buy Oil for a buildable Oil Power Plant when Coal is
                        // depleted/absent and no competing plant already stands.
                        if !coal_absent
                            || city.buildings.iter().any(|b| {
                                matches!(b.as_str(), "coal_power_plant" | "nuclear_power_plant")
                            })
                            || !g.can_produce(pid, city.id, &oil_plant)
                        {
                            return false;
                        }
                        // Prefer a fueled Nuclear alternative if already available.
                        if has_fuel("uranium")
                            && g.can_produce(
                                pid,
                                city.id,
                                &Item::Building {
                                    building: crate::name!("nuclear_power_plant"),
                                },
                            )
                        {
                            return false;
                        }
                    }
                    dark_labs_in_reach(city)
                });
            if ready {
                wants.push(GunResourceWant {
                    resource: "RESOURCE_OIL".to_string(),
                    resource_id: "oil".to_string(),
                    amount: 20,
                    minimum: 10,
                    unit: "oil_power_plant".to_string(),
                    guns: 1,
                    hit: 0.0,
                    renewal: false,
                });
            }
        }

        (wants, refill)
    }
}

/// Coal for the remaining shortfall and the full recurring load, rounded per city.
/// On a mixed grid the host does not say which plant served each city.
/// Keep counting only the shortfall there.
fn coal_burn(g: &Game, pid: usize) -> (f64, f64) {
    let ours = || g.cities.values().filter(|city| city.owner == pid);
    let plant = crate::name!("coal_power_plant");
    let plants: Vec<Pos> = ours()
        .filter(|city| {
            city.buildings.contains(&plant)
                && !city.pillaged_buildings.contains(&plant)
                && active_district(g, city, crate::name!("industrial_zone"))
        })
        .filter_map(|city| g.city_district_family_position(city, crate::name!("industrial_zone")))
        .collect();
    if plants.is_empty() {
        return (0.0, 0.0);
    }
    let mixed_grid = ours().any(|city| {
        city.buildings.iter().any(|b| {
            matches!(b.as_str(), "oil_power_plant" | "nuclear_power_plant")
                && !city.pillaged_buildings.contains(b)
        }) && active_district(g, city, crate::name!("industrial_zone"))
    });
    ours()
        .filter(|city| plants.iter().any(|site| g.wdist(*site, city.pos) <= 6))
        .fold((0.0, 0.0), |(remaining, recurring), city| {
            // Income is gross. In 042750Z on turn 147 the plants served
            // part of a six-Coal load. Just two more Coal would have lit
            // the dark cities, but the three arriving were already in use.
            let unmet = super::plant_reads_the_grid::power_short(g, city);
            let need = if mixed_grid {
                unmet
            } else {
                g.city_plant_power_need(city)
            };
            (
                remaining + (unmet / 4.0).ceil(),
                recurring + (need / 4.0).ceil(),
            )
        })
}

// The Game helper is private to its module. These two non-Encampment
// families are active precisely when their completed district is unpillaged.
fn active_district(g: &Game, city: &crate::game::City, family: Name) -> bool {
    city.districts.iter().any(|(district, pos)| {
        g.district_family(*district) == family && g.map.get(*pos).is_some_and(|tile| !tile.pillaged)
    })
}

#[cfg(test)]
mod tests;
