//! `water-mills-and-shipyards-compound-city-output` (opt-in): claims high-ROI
//! peacetime production, food, housing, and trade-route multipliers —
//! Shipyards (in strong-adjacency Harbors), Lighthouses (in coastal or
//! housing-tight Harbors), and Water Mills (in grain-rich or early river
//! cities) — across every victory lane, max 1 city per turn.
//!
//! Directly targets the proven `+20% Production`, `+2 Housing/city`, and
//! `+20% Gold` win levers while sparing all wartime, defended, paused,
//! near-done, and core victory queues.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `water-mills-and-shipyards-compound-city-output:`.

use super::*;

const SHIPYARD_MAX_STANDARD_TURNS: u32 = 9;
const LIGHTHOUSE_MAX_STANDARD_TURNS: u32 = 8;
const WATER_MILL_MAX_STANDARD_TURNS: u32 = 7;

impl AdvancedAi {
    fn output_building_head_may_defer(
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
                        | "commercial_hub"
                        | "harbor"
                        | "aqueduct"
                        | "dam"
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
                        | "water_mill"
                        | "lighthouse"
                        | "shipyard"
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
                        | "market"
                        | "bank"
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

    fn best_output_multiplier_for_city(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<(u8, Item, f64)> {
        let city = &g.cities[&cid];
        let coast_tiles = city
            .owned_tiles
            .iter()
            .filter(|pos| g.map.get(**pos).is_some_and(|t| t.terrain == "coast"))
            .count();

        if let Some((harbor_dist, harbor_pos)) = city
            .districts
            .iter()
            .find(|(dist, _)| g.district_family(**dist) == "harbor")
            .map(|(d, p)| (*d, *p))
        {
            if let Some(shipyard) = BasicAi::civ_building(g, pid, cid, "shipyard") {
                if g.can_produce(pid, cid, &shipyard) {
                    let harbor_gold = g
                        .district_adjacency_assuming(harbor_dist, harbor_pos, None, None)
                        .gold;
                    let turns = self.production_build_turns(g, pid, cid, &shipyard);
                    let cap = g.standard_duration(SHIPYARD_MAX_STANDARD_TURNS) as f64;
                    if (harbor_gold >= 2.0 || coast_tiles >= 3)
                        && turns.is_finite()
                        && turns > 0.0
                        && turns <= cap
                    {
                        return Some((3, shipyard, turns));
                    }
                }
            }
            if let Some(lighthouse) = BasicAi::civ_building(g, pid, cid, "lighthouse") {
                if g.can_produce(pid, cid, &lighthouse) {
                    let turns = self.production_build_turns(g, pid, cid, &lighthouse);
                    let cap = g.standard_duration(LIGHTHOUSE_MAX_STANDARD_TURNS) as f64;
                    if (coast_tiles >= 2 || g.city_housing_headroom(city) < 2.0)
                        && turns.is_finite()
                        && turns > 0.0
                        && turns <= cap
                    {
                        return Some((2, lighthouse, turns));
                    }
                }
            }
        }

        if let Some(water_mill) = BasicAi::civ_building(g, pid, cid, "water_mill") {
            if g.can_produce(pid, cid, &water_mill) {
                let grain_tiles = city
                    .owned_tiles
                    .iter()
                    .filter(|pos| {
                        g.map.get(**pos).is_some_and(|t| {
                            matches!(t.resource.as_deref(), Some("wheat" | "rice" | "maize"))
                        })
                    })
                    .count();
                let turns = self.production_build_turns(g, pid, cid, &water_mill);
                let cap = g.standard_duration(WATER_MILL_MAX_STANDARD_TURNS) as f64;
                let early_quick = city.pop <= 7 && turns <= g.standard_duration(6) as f64;
                if (grain_tiles >= 1 || early_quick)
                    && turns.is_finite()
                    && turns > 0.0
                    && turns <= cap
                {
                    return Some((1, water_mill, turns));
                }
            }
        }
        None
    }

    /// Claim at most one Shipyard, Lighthouse, or Water Mill per turn in a
    /// safe peacetime city across any victory lane. Exact no-op when off or
    /// frozen.
    pub(super) fn claim_water_mills_and_shipyards(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.water_mills_and_shipyards_compound_city_output
            || !self.plays_planning_rules()
            || plan.strategy == GrandStrategy::Recovery
            || g.at_war_with_a_major(pid)
        {
            return;
        }
        type OutputKey = (u8, std::cmp::Reverse<i64>, std::cmp::Reverse<u32>);
        let mut best: Option<(OutputKey, u32, Item, f64)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || self.pillaged_repair_item(g, pid, cid).is_some()
                || self.paused_district_finish_item(g, pid, cid).is_some()
            {
                continue;
            }
            let Some((tier, item, turns)) = self.best_output_multiplier_for_city(g, pid, cid)
            else {
                continue;
            };
            if let Some(head) = city.queue.first() {
                if head == &item || !self.output_building_head_may_defer(g, pid, cid, plan, head) {
                    continue;
                }
            }
            let key = (
                tier,
                std::cmp::Reverse((turns * 10.0).round() as i64),
                std::cmp::Reverse(cid),
            );
            if best.as_ref().is_none_or(|cur| key > cur.0) {
                best = Some((key, cid, item, turns));
            }
        }
        let Some((_, cid, item, turns)) = best else {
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
                "{name} claims {} to compound city output", Self::plain_item(&item);
                "water-mills-and-shipyards-compound-city-output: {:.1} turns on a safe peacetime queue",
                turns);
        }
    }
}

#[cfg(test)]
mod tests;
