//! `housing-claims-sewers-and-neighborhoods` (opt-in): claims Charming or
//! Breathtaking Neighborhoods (+4..+6 Housing, zero specialty district slot)
//! or Sewers (+2 Housing, zero district slot) in safe housing-bound cities,
//! and lifts Neighborhood pricing across all non-Recovery strategies once a
//! developed city approaches its housing ceiling.
//!
//! Directly targets the proven `+2 Housing/city` win lever (unlocking
//! `pop >= 15` yield doubling for Rationalism, Free Market, and Grand Opera,
//! and avoiding -50%/-75% housing growth stalls).
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `housing-claims-sewers-and-neighborhoods:`.

use super::*;

/// Minimum city population before claiming a Sewer or Neighborhood.
const HOUSING_CLAIM_MIN_POP: i32 = 6;
/// Maximum remaining housing headroom (`housing - pop`) to trigger a claim.
const HOUSING_CLAIM_MAX_HEADROOM: f64 = 1.5;
/// Maximum standard-speed turns to claim a Neighborhood.
const NEIGHBORHOOD_MAX_STANDARD_TURNS: u32 = 10;
/// Maximum standard-speed turns to claim a Sewer.
const SEWER_MAX_STANDARD_TURNS: u32 = 9;
/// Minimum tile appeal (Charming = +2) for a Neighborhood claim.
const NEIGHBORHOOD_MIN_APPEAL: i32 = 2;

impl AdvancedAi {
    /// Pricing lift for high-appeal Neighborhoods in `district_production_value`
    /// across every non-Recovery strategy when a developed city nears its
    /// housing cap. Zero when off or frozen.
    pub(super) fn housing_neighborhood_district_bonus(
        &self,
        g: &Game,
        _pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        family: &str,
        pos: Pos,
    ) -> f64 {
        if !self.housing_claims_sewers_and_neighborhoods
            || !self.plays_planning_rules()
            || family != "neighborhood"
            || plan.strategy == GrandStrategy::Recovery
        {
            return 0.0;
        }
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        if city.pop < 7 || g.city_housing_headroom(city) >= 2.0 {
            return 0.0;
        }
        let appeal = g.tile_appeal(pos);
        if appeal >= 4 {
            135.0
        } else if appeal >= NEIGHBORHOOD_MIN_APPEAL {
            95.0
        } else {
            0.0
        }
    }

    fn housing_claim_head_may_defer(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        head: &Item,
    ) -> bool {
        if self.near_done_head_holds(g, pid, cid, plan, head)
            || self.early_settler_floor_holds(g, pid, cid, plan)
            || self.bound_granary_holds(g, pid, cid, plan, head)
            || self.capped_aqueduct_holds(g, pid, cid, plan, head)
            || self.producer_zone_claim_holds(g, pid, cid, plan, head)
            || self.factory_claim_holds(g, pid, cid, plan, head)
            || self.stuck_trade_slot_market_holds(g, pid, cid, plan, head)
            || self.science_road_build_holds(g, pid, cid, plan, head)
            || self.capital_door_defender_holds(g, pid, cid, head)
            || self.post_peace_defender_holds(g, pid, head)
        {
            return false;
        }
        match head {
            Item::Wonder { .. }
            | Item::Project { .. }
            | Item::Repair { .. }
            | Item::Product { .. } => false,
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                if *unit == "settler" || *unit == "builder" || *unit == "trader" {
                    return false;
                }
                g.rules
                    .units
                    .get(*unit)
                    .is_some_and(|spec| spec.class != "military")
            }
            Item::District { district, .. } => {
                let family = g.district_family(*district);
                !matches!(
                    family.as_str(),
                    "spaceport"
                        | "campus"
                        | "theater_square"
                        | "industrial_zone"
                        | "holy_site"
                        | "aqueduct"
                        | "dam"
                        | "neighborhood"
                )
            }
            Item::Building { building } => {
                if matches!(
                    building.as_str(),
                    "walls"
                        | "medieval_walls"
                        | "renaissance_walls"
                        | "tsikhe"
                        | "granary"
                        | "sewer"
                        | "shrine"
                        | "temple"
                        | "library"
                        | "university"
                        | "research_lab"
                        | "workshop"
                        | "factory"
                        | "coal_power_plant"
                        | "oil_power_plant"
                        | "nuclear_power_plant"
                        | "amphitheater"
                        | "art_museum"
                        | "archaeological_museum"
                        | "broadcast_center"
                        | "consulate"
                        | "chancery"
                ) {
                    return false;
                }
                !g.rules
                    .buildings
                    .get(*building)
                    .is_some_and(|spec| spec.outer_defense > 0)
            }
        }
    }

    fn best_housing_item_for_city(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<(Item, f64, u8)> {
        let nbhd_dist = BasicAi::civ_district(g, pid, "neighborhood");
        let nbhd_cap = g.standard_duration(NEIGHBORHOOD_MAX_STANDARD_TURNS) as f64;
        let best_nbhd = g
            .district_sites(cid, nbhd_dist)
            .into_iter()
            .filter_map(|pos| {
                let appeal = g.tile_appeal(pos);
                if appeal < NEIGHBORHOOD_MIN_APPEAL {
                    return None;
                }
                let item = Item::District {
                    district: nbhd_dist,
                    pos,
                };
                if !g.can_produce(pid, cid, &item) {
                    return None;
                }
                let turns = self.production_build_turns(g, pid, cid, &item);
                if !turns.is_finite() || turns <= 0.0 || turns > nbhd_cap {
                    return None;
                }
                let clean = g
                    .map
                    .get(pos)
                    .is_some_and(|t| t.improvement.is_none() && t.resource.is_none());
                Some((appeal, clean, pos, item, turns))
            })
            .max_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| a.1.cmp(&b.1))
                    .then_with(|| b.2.cmp(&a.2))
            });
        if let Some((_, _, _, item, turns)) = best_nbhd {
            return Some((item, turns, 2));
        }

        let sewer = BasicAi::civ_building(g, pid, cid, "sewer")?;
        if !g.can_produce(pid, cid, &sewer) {
            return None;
        }
        let turns = self.production_build_turns(g, pid, cid, &sewer);
        let sewer_cap = g.standard_duration(SEWER_MAX_STANDARD_TURNS) as f64;
        (turns.is_finite() && turns > 0.0 && turns <= sewer_cap).then_some((sewer, turns, 1))
    }

    /// Claim at most one Charming/Breathtaking Neighborhood or Sewer per turn
    /// in the most housing-bound safe developed city. Exact no-op when off or
    /// frozen.
    pub(super) fn claim_housing_sewers_and_neighborhoods(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.housing_claims_sewers_and_neighborhoods
            || !self.plays_planning_rules()
            || plan.strategy == GrandStrategy::Recovery
        {
            return;
        }
        type HousingKey = (i64, std::cmp::Reverse<i32>, std::cmp::Reverse<u8>, u32);
        let mut best: Option<(HousingKey, Item, f64)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.pop < HOUSING_CLAIM_MIN_POP
                || plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || self.pillaged_repair_item(g, pid, cid).is_some()
                || self.paused_district_finish_item(g, pid, cid).is_some()
            {
                continue;
            }
            let headroom = g.city_housing_headroom(city);
            if headroom >= HOUSING_CLAIM_MAX_HEADROOM {
                continue;
            }
            let Some((item, turns, tier)) = self.best_housing_item_for_city(g, pid, cid) else {
                continue;
            };
            if let Some(head) = city.queue.first() {
                if head == &item || !self.housing_claim_head_may_defer(g, pid, cid, plan, head) {
                    continue;
                }
            }
            let headroom_key = (headroom * 10.0).round() as i64;
            let key = (
                headroom_key,
                std::cmp::Reverse(city.pop),
                std::cmp::Reverse(tier),
                cid,
            );
            if best.as_ref().is_none_or(|cur| key < cur.0) {
                best = Some((key, item, turns));
            }
        }
        let Some(((_, _, _, cid), item, turns)) = best else {
            return;
        };
        let name = g.cities[&cid].name.clone();
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Cities, Decision,
                "{name} claims {} for housing headroom", Self::plain_item(&item);
                "housing-claims-sewers-and-neighborhoods: pop {} with {:.1} headroom, {:.1} turns",
                g.cities[&cid].pop, g.city_housing_headroom(&g.cities[&cid]), turns);
        }
    }
}

#[cfg(test)]
mod tests;
