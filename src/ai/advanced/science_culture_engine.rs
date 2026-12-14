//! `science-seat-builds-the-culture-engine`: once a Science seat has its
//! opening Campus core standing, safe Campus-complete cities claim up to two
//! Theater Squares and their Amphitheaters ahead of routine filler work so
//! mid-game Culture reaches Communism, Space Race and Globalization on time.
//!
//! **Why (live T12 Deity Science, 9 runs reaching t130+, 2026-12-13..14).**
//! - `science-seat-monuments` raised Monuments across every Science empire
//!   (5–9 Monuments by t150), yet 8 of 9 Deity Science runs still had 0 Theater
//!   Squares and 9 of 9 had 0 Amphitheaters at t100 (median 27 Culture/turn,
//!   18 civics). By t150, 4 of 7 runs still held 0 Theater Squares, another
//!   (`civvis-t12-20261213T114106Z`) held 3 Theater Squares with 0
//!   Amphitheaters, and all 7 of 7 remained stuck in Merchant Republic at
//!   40–62 Culture/turn (24–28 civics vs rivals' 35–54) — missing Communism
//!   (`+10% Science`, `+0.6 Production` per citizen in governed cities, 8
//!   policy slots), Space Race (`Integrated Space Cell`), and Globalization
//!   (`International Space Agency`).
//! - `culture-defense-theater-2` only claims idle queues and skips the rest of
//!   the empire when `campus-buildings-first` redirects the strongest producer
//!   to a Campus building; it also never claims Amphitheaters once a Theater
//!   Square finishes. `culture-seat-theater-first` only serves Culture seats.
//!
//! **What the gene does.** While the active victory target is Science,
//! `drama_poetry` is unlocked, at least one of `class_struggle`, `space_race`,
//! or `globalization` is still missing, the empire is solvent, and at least
//! [`SCIENCE_CULTURE_MIN_CAMPUSES`] standing Campuses (with at least one
//! Campus building) anchor the Science opening:
//! 1. **Amphitheaters first (cap [`SCIENCE_CULTURE_TARGET`]):** if standing
//!    plus queued Amphitheaters number fewer than [`SCIENCE_CULTURE_TARGET`],
//!    the fastest safe city holding an unpillaged Theater Square and no owed
//!    Campus building claims its Amphitheater (or civ replacement) within
//!    [`SCIENCE_CULTURE_MAX_STANDARD_TURNS`] standard turns.
//! 2. **Theater Squares (cap [`SCIENCE_CULTURE_TARGET`]):** if standing plus
//!    queued Theater Squares number fewer than [`SCIENCE_CULTURE_TARGET`], the
//!    fastest safe city holding an unpillaged Campus, no owed Campus building,
//!    no pending Granary housing reserve, and no active Industrial Zone
//!    producer claim takes its Theater Square (or civ replacement) within
//!    [`SCIENCE_CULTURE_MAX_STANDARD_TURNS`] standard turns.
//! 3. **Strict non-displacement:** never displaces Settlers, Campus districts or
//!    buildings, Spaceports, Projects, Repairs, Industrial Zones/Workshops/
//!    Factories/Power Plants, Commercial Hubs/Harbors/Trade buildings,
//!    Monuments, Granaries, Aqueducts, Flood Barriers, Walls, Wonders, Spies,
//!    Traders, wartime or deterrent military units, items finishing this turn,
//!    or near-done invested work.
//! 4. **Queue hold ([`AdvancedAi::science_culture_engine_holds`]):** keeps the
//!    claimed Theater Square or Amphitheater intact against governor rescoring
//!    and routine claims while the city stays safe and eligible.
//!
//! Exact no-op while the gene is off or for any victory target other than
//! Science.

use super::*;

/// Standing Campuses required before a Science seat diverts two slots to its
/// mid-game Culture engine.
pub(crate) const SCIENCE_CULTURE_MIN_CAMPUSES: usize = 3;

/// Empire-wide cap on standing plus queued Theater Squares (and Amphitheaters)
/// claimed by this gene.
pub(crate) const SCIENCE_CULTURE_TARGET: usize = 2;

/// Maximum Standard-speed build duration for a claimed Theater Square or
/// Amphitheater (~12 Online turns).
pub(crate) const SCIENCE_CULTURE_MAX_STANDARD_TURNS: u32 = 18;

/// Minimum remaining game turns after completion so late-endgame turns are not
/// spent opening a new Culture district.
pub(crate) const SCIENCE_CULTURE_MIN_REMAINING_TURNS: f64 = 25.0;

/// Distance within which an at-war major's military unit holds a city's
/// Culture-engine claim.
pub(crate) const SCIENCE_CULTURE_THREAT_RADIUS: i32 = 6;

impl AdvancedAi {
    /// Whether `science-seat-builds-the-culture-engine` is active on this turn:
    /// Science seat, `drama_poetry` unlocked, late Science civics still open,
    /// solvent, and at least [`SCIENCE_CULTURE_MIN_CAMPUSES`] standing Campuses
    /// plus at least one Campus building already built.
    fn science_culture_engine_active(&self, g: &Game, pid: usize, city_ids: &[u32]) -> bool {
        if !self.science_seat_builds_the_culture_engine
            || self.active_victory_target(g) != Some(VictoryTarget::Science)
        {
            return false;
        }
        let player = &g.players[pid];
        if !player.civics.contains(&crate::name!("drama_poetry"))
            || (player.civics.contains(&crate::name!("class_struggle"))
                && player.civics.contains(&crate::name!("space_race"))
                && player.civics.contains(&crate::name!("globalization")))
        {
            return false;
        }
        let recovery_reserve = 100.0 + 25.0 * city_ids.len() as f64;
        if player.gold_per_turn < -0.5 && player.gold < recovery_reserve {
            return false;
        }
        let mut campuses = 0usize;
        let mut has_campus_building = false;
        for &cid in city_ids {
            let city = &g.cities[&cid];
            if Self::city_has_unpillaged_district_family(g, city, crate::name!("campus")) {
                campuses += 1;
            }
            if !has_campus_building {
                has_campus_building = city.buildings.iter().any(|building| {
                    g.rules
                        .buildings
                        .get(*building)
                        .and_then(|spec| spec.district)
                        .is_some_and(|district| g.district_family(district) == "campus")
                });
            }
        }
        campuses >= SCIENCE_CULTURE_MIN_CAMPUSES && has_campus_building
    }

    fn city_has_unpillaged_district_family(
        g: &Game,
        city: &crate::game::City,
        family: Name,
    ) -> bool {
        city.districts.iter().any(|(district, pos)| {
            g.district_family(*district) == family
                && g.map.get(*pos).is_some_and(|tile| !tile.pillaged)
        })
    }

    fn science_culture_city_safe(g: &Game, pid: usize, cid: u32, plan: &StrategicPlan) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return false;
        }
        !g.units.values().any(|unit| {
            unit.owner != pid
                && g.is_at_war(pid, unit.owner)
                && g.rules
                    .units
                    .get(unit.kind)
                    .is_some_and(|spec| spec.class == "military")
                && g.wdist(city.pos, unit.pos) <= SCIENCE_CULTURE_THREAT_RADIUS
        })
    }

    fn science_culture_build_turns(g: &Game, pid: usize, cid: u32, item: &Item) -> Option<f64> {
        let turns = g.host_production_turns(cid, item).unwrap_or_else(|| {
            (g.item_cost_for_city(pid, cid, item) - g.item_invested_production(cid, item)).max(0.0)
                / g.city_yields(cid).production.max(0.5)
        });
        let cap = g.standard_duration(SCIENCE_CULTURE_MAX_STANDARD_TURNS) as f64;
        (turns.is_finite()
            && turns > 0.0
            && turns <= cap
            && g.max_turns.saturating_sub(g.turn) as f64
                > turns + SCIENCE_CULTURE_MIN_REMAINING_TURNS)
            .then_some(turns)
    }

    /// Whether the current queue head `item` may wait (keeping its invested
    /// progress) for a Science-seat Theater Square or Amphitheater.
    fn science_culture_may_defer(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
        at_major_war: bool,
    ) -> bool {
        let invested = g.item_invested_production(cid, item);
        let remaining = g.item_cost_for_city(pid, cid, item) - invested;
        if remaining <= g.city_yields(cid).production {
            return false;
        }
        if invested > 0.0
            && self.production_build_turns(g, pid, cid, item)
                <= super::near_done_work_finishes::NEAR_DONE_MAX_TURNS
        {
            return false;
        }
        if self.early_settler_floor_holds(g, pid, cid, plan)
            || self.bound_granary_holds(g, pid, cid, plan, item)
            || self.capital_monument_holds(g, pid, cid, plan, item)
            || self.culture_monument_holds(g, pid, cid, plan, item)
            || self.deterrence_unit_holds(g, pid, item)
            || self.idle_route_trader_holds(g, pid, cid, plan, item)
            || self.backlog_builder_holds(g, pid, cid, plan, item)
            || self.capped_aqueduct_holds(g, pid, cid, plan, item)
            || self.trade_district_claim_holds(g, pid, cid, plan, item)
            || self.campus_building_claim_holds(g, pid, cid, plan, item)
            || self.free_slot_campus_holds(g, pid, cid, plan, item)
            || Self::science_head(g, item)
            || Self::live_gp_cultural_building_commitment(g, pid, cid, item)
        {
            return false;
        }
        match item {
            Item::Unit { unit } => {
                if matches!(unit.as_str(), "settler" | "spy" | "trader")
                    || Self::queued_wall_breaker(g, item)
                {
                    return false;
                }
                match g.rules.units.get(*unit) {
                    Some(spec) if spec.class == "military" => !at_major_war,
                    Some(_) => matches!(unit.as_str(), "builder" | "scout"),
                    None => false,
                }
            }
            Item::Building { building } => {
                let Some(spec) = g.rules.buildings.get(*building) else {
                    return false;
                };
                if spec.wonder {
                    return false;
                }
                let canonical = spec.replaces.unwrap_or(*building);
                if matches!(
                    canonical.as_str(),
                    "walls"
                        | "medieval_walls"
                        | "renaissance_walls"
                        | "monument"
                        | "granary"
                        | "flood_barrier"
                        | "amphitheater"
                        | "workshop"
                        | "factory"
                        | "coal_power_plant"
                        | "oil_power_plant"
                        | "nuclear_power_plant"
                        | "market"
                        | "bank"
                        | "stock_exchange"
                        | "lighthouse"
                        | "shipyard"
                        | "seaport"
                ) {
                    return false;
                }
                !spec.district.is_some_and(|district| {
                    matches!(
                        g.district_family(district).as_str(),
                        "campus" | "industrial_zone" | "commercial_hub" | "harbor" | "spaceport"
                    )
                })
            }
            Item::District { district, .. } => !matches!(
                g.district_family(*district).as_str(),
                "campus"
                    | "spaceport"
                    | "industrial_zone"
                    | "commercial_hub"
                    | "harbor"
                    | "theater_square"
                    | "aqueduct"
                    | "government_plaza"
                    | "diplomatic_quarter"
            ),
            _ => false,
        }
    }

    /// Whether `item` at the head of `cid` is a Theater Square or Amphitheater
    /// protected by `science-seat-builds-the-culture-engine`. Always false with
    /// the gene off or for any target other than Science.
    pub(super) fn science_culture_engine_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.science_seat_builds_the_culture_engine
            || self.active_victory_target(g) != Some(VictoryTarget::Science)
        {
            return false;
        }
        let city_ids = g.player_city_ids(pid);
        if !self.science_culture_engine_active(g, pid, &city_ids)
            || !Self::science_culture_city_safe(g, pid, cid, plan)
        {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.queue.first() != Some(item) {
            return false;
        }
        match item {
            Item::District { district, .. } => {
                g.district_family(*district) == "theater_square"
                    && !g.city_has_district_family(city, crate::name!("theater_square"))
            }
            Item::Building { building } => {
                g.building_is_family(*building, crate::name!("amphitheater"))
                    && Self::city_has_unpillaged_district_family(
                        g,
                        city,
                        crate::name!("theater_square"),
                    )
                    && !city
                        .buildings
                        .iter()
                        .any(|b| g.building_is_family(*b, crate::name!("amphitheater")))
            }
            _ => false,
        }
    }

    /// Claim up to [`SCIENCE_CULTURE_TARGET`] Amphitheaters (in standing
    /// Theater Square cities) and up to [`SCIENCE_CULTURE_TARGET`] Theater
    /// Squares (in safe Campus-complete cities) for a Science seat. Exact no-op
    /// while the gene is off or for any non-Science target.
    pub(super) fn claim_science_culture_engine(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.science_seat_builds_the_culture_engine
            || self.active_victory_target(g) != Some(VictoryTarget::Science)
        {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        if !self.science_culture_engine_active(g, pid, &city_ids) {
            return;
        }
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_barbarian
                && !other.is_minor
                && g.is_at_war(pid, other.id)
        });
        let settlers = self.counts(g, pid).settlers;

        // Pass 1: finish Amphitheaters in standing Theater Squares first.
        let amphitheaters_held = city_ids
            .iter()
            .filter(|cid| {
                let city = &g.cities[cid];
                city.buildings
                    .iter()
                    .any(|b| g.building_is_family(*b, crate::name!("amphitheater")))
                    || matches!(
                        city.queue.first(),
                        Some(Item::Building { building })
                            if g.building_is_family(*building, crate::name!("amphitheater"))
                    )
            })
            .count();
        if amphitheaters_held < SCIENCE_CULTURE_TARGET {
            let best_amp = city_ids
                .iter()
                .filter_map(|&cid| {
                    if !Self::science_culture_city_safe(g, pid, cid, plan) {
                        return None;
                    }
                    let city = &g.cities[&cid];
                    if !Self::city_has_unpillaged_district_family(
                        g,
                        city,
                        crate::name!("theater_square"),
                    ) || BasicAi::campus_building_item(g, pid, cid).is_some()
                    {
                        return None;
                    }
                    let item = BasicAi::civ_building(g, pid, cid, "amphitheater")?;
                    if city.queue.first() == Some(&item) {
                        return None;
                    }
                    match city.queue.first() {
                        Some(head) => {
                            if !self.science_culture_may_defer(
                                g,
                                pid,
                                cid,
                                plan,
                                head,
                                at_major_war,
                            ) {
                                return None;
                            }
                        }
                        None => {
                            if self.base.settler_due(g, pid, cid, city_ids.len(), settlers) {
                                return None;
                            }
                        }
                    }
                    let turns = Self::science_culture_build_turns(g, pid, cid, &item)?;
                    Some((turns, cid, item))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            if let Some((turns, cid, item)) = best_amp {
                let ahead = g.cities[&cid].queue.first().map_or_else(
                    || "an idle queue".to_string(),
                    |head| format!("{} (it keeps its progress)", Self::plain_item(head)),
                );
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
                           "{name} raises its {} for the Science civics", Self::plain_item(&item);
                           "science-seat-builds-the-culture-engine: {turns:.1} turns, ahead of {ahead}");
                }
            }
        }

        // Pass 2: claim up to SCIENCE_CULTURE_TARGET Theater Squares across the empire.
        let theaters_held = city_ids
            .iter()
            .filter(|cid| {
                let city = &g.cities[cid];
                g.city_has_district_family(city, crate::name!("theater_square"))
                    || matches!(
                        city.queue.first(),
                        Some(Item::District { district, .. })
                            if g.district_family(*district) == "theater_square"
                    )
            })
            .count();
        if theaters_held < SCIENCE_CULTURE_TARGET {
            let best_theater = city_ids
                .iter()
                .filter_map(|&cid| {
                    if !Self::science_culture_city_safe(g, pid, cid, plan) {
                        return None;
                    }
                    let city = &g.cities[&cid];
                    if !Self::city_has_unpillaged_district_family(g, city, crate::name!("campus"))
                        || g.city_has_district_family(city, crate::name!("theater_square"))
                        || BasicAi::campus_building_item(g, pid, cid).is_some()
                        || matches!(
                            BasicAi::housing_reserve_item(g, pid, cid),
                            Some(Item::Building { .. })
                        )
                        || (self.industrial_zone_in_the_producers
                            && self
                                .base
                                .industrial_zone_producer_item(
                                    g,
                                    pid,
                                    cid,
                                    city_ids.len(),
                                    plan.threatened_city,
                                )
                                .is_some())
                    {
                        return None;
                    }
                    let item = BasicAi::first_theater_item(g, pid, cid)?;
                    if city.queue.first() == Some(&item) {
                        return None;
                    }
                    match city.queue.first() {
                        Some(head) => {
                            if !self.science_culture_may_defer(
                                g,
                                pid,
                                cid,
                                plan,
                                head,
                                at_major_war,
                            ) {
                                return None;
                            }
                        }
                        None => {
                            if self.base.settler_due(g, pid, cid, city_ids.len(), settlers) {
                                return None;
                            }
                        }
                    }
                    let turns = Self::science_culture_build_turns(g, pid, cid, &item)?;
                    Some((turns, cid, item))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            if let Some((turns, cid, item)) = best_theater {
                let ahead = g.cities[&cid].queue.first().map_or_else(
                    || "an idle queue".to_string(),
                    |head| format!("{} (it keeps its progress)", Self::plain_item(head)),
                );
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
                           "{name} claims its {} for the Science civics", Self::plain_item(&item);
                           "science-seat-builds-the-culture-engine: {turns:.1} turns, ahead of {ahead}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
