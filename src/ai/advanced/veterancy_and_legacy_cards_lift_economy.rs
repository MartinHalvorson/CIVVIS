//! Opt-in gene `veterancy-and-legacy-cards-lift-economy`: slot seven high-impact
//! engine-implemented policy cards that previously had zero live AI references:
//! 1. `veterancy` (Military @ Military Training): `+30%` Production on Harbors,
//!    Encampments, and all their buildings (`lighthouse`/`shipyard`/`seaport`/
//!    `barracks`/`stable`/`armory`/`military_academy`).
//! 2. `national_identity` (Military @ Nationalism): `-50%` wounded combat
//!    penalty on all damaged military units and garrisoned cities/walls.
//! 3. `gov_monarchy` (Wildcard legacy): `+1` Housing per Wall level in every
//!    walled city and `+2` Diplomatic Favor/turn per Renaissance Wall.
//! 4. `gov_autocracy` (Wildcard legacy): `+1` to all 6 yields for the Palace
//!    and every Government Plaza and Diplomatic Quarter building.
//! 5. `gov_merchant_republic` (Wildcard legacy): `+10%` Gold in every city
//!    with a Governor.
//! 6. `nuclear_espionage` (Diplomatic @ Nuclear Program): `+1` extra tech boost
//!    on every Spy Steal Technology mission.
//! 7. `international_waters` (Military @ Cold War): `+100%` Production on naval
//!    military units.
//!
//! Off by default (`veterancy_and_legacy_cards_lift_economy = false`) and gated
//! on `self.plays_planning_rules()` for exact frozen/legacy rival parity.

use super::*;

impl AdvancedAi {
    /// Append high-value untapped Military, Diplomatic, and Government Legacy
    /// cards into `core_power` inside `protect_empire_yield_cards` whenever the
    /// live board pays for them. Exact no-op while the gene is off.
    pub(super) fn apply_veterancy_and_legacy_cards(
        &self,
        g: &Game,
        pid: usize,
        cities: &[u32],
        at_major_war: bool,
        core_power: &mut Vec<&'static str>,
    ) {
        if !self.veterancy_and_legacy_cards_lift_economy
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || cities.is_empty()
        {
            return;
        }
        let player = &g.players[pid];
        let offered = |card: &str| {
            let name = Name::new(card);
            player.policies.contains(&name) || g.policy_available(pid, name)
        };

        // 1. `veterancy` (+30% Production on Harbor, Encampment, and buildings).
        if offered("veterancy") {
            let building_vet_item = cities.iter().any(|cid| {
                g.cities[cid].queue.first().is_some_and(|item| match item {
                    Item::District { district, .. } => matches!(
                        g.district_family(*district).as_str(),
                        "harbor" | "encampment"
                    ),
                    Item::Building { building } => g
                        .rules
                        .buildings
                        .get(building)
                        .and_then(|spec| spec.district)
                        .is_some_and(|d| matches!(d.as_str(), "harbor" | "encampment")),
                    _ => false,
                })
            });
            let pending_port_or_camp = cities
                .iter()
                .filter(|cid| {
                    let city = &g.cities[cid];
                    let has_harbor = city
                        .districts
                        .keys()
                        .any(|d| g.district_family(*d) == "harbor");
                    let has_camp = city
                        .districts
                        .keys()
                        .any(|d| g.district_family(*d) == "encampment");
                    (has_harbor && !city.buildings.iter().any(|b| *b == "shipyard"))
                        || (has_camp && !city.buildings.iter().any(|b| *b == "armory"))
                })
                .count();
            if building_vet_item || pending_port_or_camp >= 2 {
                core_power.push("veterancy");
            }
        }

        // 2. `national_identity` (-50% wounded combat penalty on units & cities).
        if offered("national_identity") {
            let wounded_units = g
                .units
                .values()
                .filter(|u| {
                    u.owner == pid
                        && u.hp > 0
                        && u.hp < 85
                        && g.rules.units[u.kind].class == "military"
                })
                .count();
            let damaged_city = cities.iter().any(|cid| {
                let city = &g.cities[cid];
                city.hp < CITY_MAX_HP || city.wall_hp < g.city_max_wall_hp(city)
            });
            if at_major_war || wounded_units >= 2 || damaged_city {
                core_power.push("national_identity");
            }
        }

        // 3. `gov_monarchy` (+1 Housing/Wall level + +2 Favor/Renaissance Wall).
        if offered("gov_monarchy") {
            let mut walled_cities = 0usize;
            let mut tight_walled = 0usize;
            let mut ren_walls = 0usize;
            for cid in cities {
                let city = &g.cities[cid];
                let walls = city
                    .buildings
                    .iter()
                    .filter(|b| g.rules.is_wall(**b))
                    .count();
                if walls > 0 {
                    walled_cities += 1;
                    if g.city_housing_headroom(city) <= 3.0 {
                        tight_walled += 1;
                    }
                }
                if city.buildings.iter().any(|b| {
                    let spec = &g.rules.buildings[b];
                    *b == "renaissance_walls"
                        || spec.replaces == Some(Name::new("renaissance_walls"))
                }) {
                    ren_walls += 1;
                }
            }
            if ren_walls >= 1
                || (walled_cities >= 2 && (tight_walled >= 1 || g.victory_conditions.diplomatic))
            {
                core_power.push("gov_monarchy");
            }
        }

        // 4. `gov_autocracy` (+1 to all 6 yields for Palace + Plaza + DQ buildings).
        if offered("gov_autocracy") {
            let mut bonus_buildings = 0usize;
            for cid in cities {
                let city = &g.cities[cid];
                if city.is_capital {
                    bonus_buildings += 1;
                }
                for b in &city.buildings {
                    if let Some(d) = g.rules.buildings.get(b).and_then(|s| s.district) {
                        if matches!(d.as_str(), "government_plaza" | "diplomatic_quarter") {
                            bonus_buildings += 1;
                        }
                    }
                }
            }
            if bonus_buildings >= 2 {
                core_power.push("gov_autocracy");
            }
        }

        // 5. `gov_merchant_republic` (+10% Gold in every city with a Governor).
        if offered("gov_merchant_republic") {
            let governed_gold: f64 = player
                .governors
                .iter()
                .copied()
                .filter(|cid| g.cities.get(cid).is_some_and(|c| c.owner == pid))
                .map(|cid| g.city_yields(cid).gold.max(0.0))
                .sum();
            if governed_gold >= 20.0 {
                core_power.push("gov_merchant_republic");
            }
        }

        // 6. `nuclear_espionage` (+1 extra tech boost on Spy Steal Technology).
        if offered("nuclear_espionage") {
            let spy_abroad = g.spies.values().any(|s| {
                s.owner == pid
                    && s.captured_by.is_none()
                    && s.city
                        .and_then(|c| g.cities.get(&c))
                        .is_some_and(|c| c.owner != pid)
            });
            if spy_abroad {
                core_power.push("nuclear_espionage");
            }
        }

        // 7. `international_waters` (+100% Production on naval military units).
        if offered("international_waters") {
            let training_ship = cities.iter().any(|cid| {
                g.cities[cid].queue.first().is_some_and(|item| match item {
                    Item::Unit { unit } | Item::Formation { unit, .. } => {
                        let spec = &g.rules.units[unit];
                        spec.class == "military" && spec.domain.as_deref() == Some("sea")
                    }
                    _ => false,
                })
            });
            if training_ship {
                core_power.push("international_waters");
            }
        }
    }
}

#[cfg(test)]
mod tests;
