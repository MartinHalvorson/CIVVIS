//! `production-first-crews-repair-and-synergize`: upgrade the `production-first`
//! opening Builder planner (`production_first/crews.rs`, active t1–120 on every
//! non-Diplomacy seat) with four core Civ VI tile-economy rules:
//!
//! 1. **0-charge pillage repairs first:** repair pillaged improvements with
//!    `Action::RepairImprovement` (zero Builder charges!) rather than spending
//!    a charge to overwrite or ignoring them.
//! 2. **Industrial Zone adjacency:** credit Mines/Quarries (`+1.0` Production)
//!    and Lumber Mills (`+0.5` Production) beside an owned Industrial Zone,
//!    doubled when `craftsmen` or `five_year_plan` is slotted.
//! 3. **Feudalism / Replaceable Parts Farm Triangles:** credit the extra Food
//!    a new Farm grants to adjacent existing Farms once `feudalism` or
//!    `replaceable_parts` is unlocked.
//! 4. **Tight-Housing priority:** triple improvement Housing weight when the
//!    owning city has `< 2.0` Housing headroom.

use super::*;

/// Multiplier for 0-charge pillage repairs: restoring an existing improvement
/// spends zero Builder charges, so its return per charge dominates new builds.
pub(super) const REPAIR_CHARGE_PRIORITY: f64 = 3.0;
/// Housing headroom below which growth is throttled and improvement Housing
/// commands higher priority.
const TIGHT_HOUSING_HEADROOM: f64 = 2.0;

/// Extra Production-equivalent synergy added by laying `lay` on `pos` for `pid`
/// in `city` beyond the single-tile `improvement_yield_change` delta.
pub(super) fn crew_synergy_bonus(
    g: &Game,
    pid: usize,
    city: &crate::game::City,
    pos: Pos,
    lay: Name,
) -> f64 {
    let mut bonus = 0.0;
    let iz_family = crate::name!("industrial_zone");
    let double_iz = g.has_policy(pid, "craftsmen") || g.has_policy(pid, "five_year_plan");
    let iz_scale = if double_iz { 2.0 } else { 1.0 };

    // 1. Industrial Zone adjacency from adjacent Mines, Quarries, and Lumber Mills.
    let iz_per_adj = match lay.as_str() {
        "mine" | "quarry" => 1.0,
        "lumber_mill" => 0.5,
        _ => 0.0,
    };
    if iz_per_adj > 0.0 {
        let adj_iz = g
            .wdisk(pos, 1)
            .into_iter()
            .filter(|&nb| nb != pos)
            .filter(|nb| {
                g.map.get(*nb).is_some_and(|t| {
                    t.district
                        .is_some_and(|d| g.district_family(d) == iz_family)
                        && t.owner_city
                            .and_then(|oc| g.cities.get(&oc))
                            .is_some_and(|c| c.owner == pid)
                })
            })
            .count();
        bonus += adj_iz as f64 * iz_per_adj * iz_scale;
    }

    // 2. Feudalism / Replaceable Parts Farm Triangle Food added to neighboring Farms.
    if lay == "farm" {
        let farm = crate::name!("farm");
        let adj_farms: Vec<Pos> = g
            .wdisk(pos, 1)
            .into_iter()
            .filter(|&nb| nb != pos)
            .filter(|nb| {
                g.map.get(*nb).is_some_and(|t| {
                    t.improvement == Some(farm)
                        && !t.pillaged
                        && t.owner_city
                            .and_then(|oc| g.cities.get(&oc))
                            .is_some_and(|c| c.owner == pid)
                })
            })
            .collect();
        if !adj_farms.is_empty() {
            if g.players[pid]
                .techs
                .contains(&crate::name!("replaceable_parts"))
            {
                // Each adjacent Farm gains +1 Food (= 0.5 Production-equivalent).
                bonus += adj_farms.len() as f64 * 0.5;
            } else if g.players[pid].civics.contains(&crate::name!("feudalism")) {
                // Under Feudalism, each adjacent Farm gains +1 Food when adding
                // this Farm brings its adjacent Farm count to an even number
                // (2, 4, or 6 — completing a Farm Triangle).
                for nb in adj_farms {
                    let nb_existing_adj = g
                        .wdisk(nb, 1)
                        .into_iter()
                        .filter(|&p2| p2 != nb && p2 != pos)
                        .filter(|p2| {
                            g.map
                                .get(*p2)
                                .is_some_and(|t| t.improvement == Some(farm) && !t.pillaged)
                        })
                        .count();
                    if (nb_existing_adj + 1) % 2 == 0 {
                        bonus += 0.5;
                    }
                }
            }
        }
    }

    // 3. Extra Housing weight when the owning city is near its Housing cap.
    let housing = g.rules.improvements[&lay].housing;
    if housing > 0.0 && g.city_housing_headroom(city) < TIGHT_HOUSING_HEADROOM {
        // Base `crews::jobs` adds `0.5 * housing`; add `+1.0 * housing` here
        // for `1.5 * housing` total when growth is throttled by Housing.
        bonus += housing;
    }

    bonus
}

#[cfg(test)]
mod tests;
