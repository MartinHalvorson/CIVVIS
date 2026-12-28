//! `industrial-zone-claims-the-producer-queue`: once Apprenticeship is known,
//! the most productive city that `industrial-zone-in-the-producers` names for
//! an Industrial Zone (or for the Workshop of the zone it holds) puts that
//! build at the head of its queue ahead of the delegated governor's
//! rescoring, over an idle queue or a deferrable head. One claim a turn. A
//! Settler, a Builder or Trader, Walls, a wonder, a project, the faith
//! defence's Holy Site, Shrine or Temple, the science and culture items
//! (Campus, Theater Square, Government Plaza, Monument, Library, University,
//! Amphitheater), a claimed Granary, Aqueduct, deterrent, Trader or backlog
//! Builder, the early Settler floor's city, a threatened or freshly attacked
//! city, a city due its Granary, a wall breaker the siege reservation queued
//! (any siege unit; [`AdvancedAi::queued_wall_breaker`]), and anything
//! finishing this turn keep their queue; at war with a major a military unit
//! keeps its queue too. The displaced item keeps its progress.
//! The ordinary treasury-recovery condition also stops a new industrial
//! claim and releases its protection: income below -0.5 Gold/turn with less
//! than 100 + 25 per city in the bank. Industry does not use the emergency
//! defender exception to that condition.
//!
//! **Why (2026-10-11 census, 38 live Immortal and 120 Emperor GC runs).** We
//! learn Apprenticeship at a median t82 at Immortal (first rival t48), but the
//! first Industrial Zone is founded a median 22 turns later (t104; Emperor 27
//! turns, t106) and stands at t112: a median 0 zones at t100, 1 at t125 and
//! 1.5 at t150 (Emperor 0 / 1 / 2). Over the turns between the technology and
//! the first zone, 58% of our producer cities' turns (two or more worked tiles
//! of 2+ Production) had a legal zone in the host's buildable list, and those
//! turns went to a military unit 39%, an ordinary building 21%, another
//! district 19% and an idle frame 20%. `industrial-zone-in-the-producers`
//! already names the zone city, but it asks the delegated governor's
//! `pick_item`, the strategic governor's idle queue and the Theater
//! reservation -- all of which read an idle queue the controller's claims and
//! the scorer take first -- so the census logged 142 of its journal lines
//! across 38 Immortal games while the first zone still waited 22 turns. A zone
//! city with its Workshop gained a median 2.8 (mean 4.0) Production over the
//! empire's zone-less cities in the same turns (the earlier 42-game census in
//! `ai/industrial_zones.rs`), and the top third of Emperor games by
//! production held 3 zones at t150 to the bottom third's 0.
//!
//! The claim reuses the producer step's own choice
//! (`BasicAi::producer_workshop_item`, then `BasicAi::producer_zone_item`:
//! among the most productive unthreatened cities with a free specialty slot,
//! not due their first Campus, on the best Production-adjacency site, done
//! within 20 turns). It runs after the Aqueduct claim and before the Prophet
//! race and the routine claims; the deterrent and the governor's rescoring
//! then leave the claimed build alone
//! ([`AdvancedAi::producer_zone_claim_holds`]). Off, nothing runs.

use super::*;

/// The fewest cities from which the claim opens a zone: the producer step's
/// own floor.
const PRODUCER_CLAIM_MIN_CITIES: usize = 3;

impl AdvancedAi {
    /// A foundation spends one of the producers' district slots. A paused one
    /// neither supplies a Workshop nor competes for the ordinary new-zone
    /// claim. Korea had 32/92 banked on turn 80 and still waited on turn 125.
    /// Reuse its exact site and only the short, host-confirmed remaining work.
    fn paused_first_producer_zone(g: &Game, pid: usize, cid: u32) -> Option<Item> {
        if g.host_buildable.is_empty()
            || !g.victory_conditions.science
            || g.victory_conditions.diplomatic
            || g.victory_conditions.religious
        {
            return None;
        }
        let city = &g.cities[&cid];
        if city.production_progress.is_empty() {
            return None;
        }
        let zone = crate::name!("industrial_zone");
        let item = city.owned_tiles.iter().find_map(|&pos| {
            let district = g
                .map
                .tiles
                .get(&pos)?
                .district_foundation
                .as_ref()?
                .district;
            (g.district_family(district) == zone).then_some(Item::District { district, pos })
        })?;
        let turns = g.host_production_turns(cid, &item)?;
        if !(turns > 0.0 && turns <= 7.0)
            || city.queue.first() == Some(&item)
            || g.item_invested_production(cid, &item) <= 0.0
            || g.player_city_ids(pid)
                .iter()
                .any(|id| g.city_has_district_family(&g.cities[id], zone))
        {
            return None;
        }
        Some(item)
    }

    /// The ordinary governor's treasury-recovery condition. An industrial
    /// reservation must not take the queue while that recovery is due.
    fn producer_zone_recovery_due(g: &Game, pid: usize, n_cities: usize) -> bool {
        g.players[pid].gold_per_turn < -0.5 && g.players[pid].gold < 100.0 + 25.0 * n_cities as f64
    }

    /// Whether the queue head `item` is a wall breaker -- a siege unit the
    /// delegated siege reservation, the breaker budget or the siege train
    /// queued for a walled assault (`reserve_delegated_domination_siege`
    /// keeps no per-city marker, so the unit itself is the mark). The
    /// Industrial Zone and Campus building claims never defer one: siege
    /// tier is what holds the post-gate captures (rival walls reach 400 at a
    /// median t111 at Immortal). Live 073131Z t76 and 065902Z t82: the
    /// Campus claim took a reserved Trebuchet's queue in replay.
    pub(super) fn queued_wall_breaker(g: &Game, item: &Item) -> bool {
        matches!(item, Item::Unit { unit }
            if g.rules.units.get(unit).is_some_and(|spec| spec.siege))
    }

    /// The Industrial Zone or Workshop `cid` would claim and how long it
    /// takes: the producer step's pick for an unthreatened city not due its
    /// Granary. `None` with the gene off.
    pub(super) fn producer_zone_claim_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<(Item, f64)> {
        if !self.industrial_zone_claims_the_producer_queue {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return None;
        }
        let n_cities = g.player_city_ids(pid).len();
        if n_cities < PRODUCER_CLAIM_MIN_CITIES
            || Self::producer_zone_recovery_due(g, pid, n_cities)
        {
            return None;
        }
        // A city within one of its housing with a Granary still to build
        // leaves its queue to the Granary claim.
        if (city.pop as f64) + 1.0 >= g.city_housing(city)
            && BasicAi::civ_building(g, pid, cid, "granary").is_some()
        {
            return None;
        }
        // On a Science seat, once the empire already has an Industrial Zone
        // underway or standing, a city with a standing Campus builds its
        // Library (cheap unlock) or Research Lab (+8-16 sci/t) before opening
        // another Industrial Zone or Workshop, while letting core producer
        // cities finish their IZs/Workshops alongside Universities.
        if self.active_victory_target(g) == Some(VictoryTarget::Science)
            && BasicAi::campus_building_item(g, pid, cid).is_some_and(|campus_item| {
                matches!(
                    super::campus_building_claims_the_queue::campus_building_rank(g, &campus_item),
                    Some(0 | 2)
                )
            })
            && g.cities.values().any(|other_city| {
                other_city.owner == pid
                    && (g.city_has_district_family(other_city, crate::name!("industrial_zone"))
                        || other_city.queue.iter().any(|queued| {
                            matches!(queued, Item::District { district, .. }
                                if g.district_family(*district) == "industrial_zone")
                        }))
            })
        {
            return None;
        }
        let threatened = plan.threatened_city;
        if self.wide_empire_scales_industrial_zones {
            let paused_first = Self::paused_first_producer_zone(g, pid, cid)
                .filter(|_| self.campus_building_claim_item(g, pid, cid, plan).is_none());
            let item = self.wide_producer_workshop_or_zone_item(
                g,
                pid,
                cid,
                paused_first,
                n_cities,
                threatened,
            )?;
            if !g.can_produce(pid, cid, &item) {
                return None;
            }
            let production = g.city_yields(cid).production;
            let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                let remaining =
                    g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
                remaining.max(0.0) / production.max(0.5)
            });
            return Some((item, turns));
        }
        let item = BasicAi::producer_workshop_item(g, pid, cid, n_cities, threatened)
            .or_else(|| {
                // Leave the one claim for another producer if the Campus
                // will immediately take this queue back (Jinju, t81).
                Self::paused_first_producer_zone(g, pid, cid)
                    .filter(|_| self.campus_building_claim_item(g, pid, cid, plan).is_none())
            })
            .or_else(|| BasicAi::producer_zone_item(g, pid, cid, n_cities, threatened))?;
        if !g.can_produce(pid, cid, &item) {
            return None;
        }
        let production = g.city_yields(cid).production;
        let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
            let remaining =
                g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
            remaining.max(0.0) / production.max(0.5)
        });
        Some((item, turns))
    }

    /// Whether `item` at the head of `cid` is an Industrial Zone or Workshop
    /// this gene would keep: still legal, in an unthreatened city of ours.
    /// The producer step stops naming a city once its zone is queued, so the
    /// hold reads the queued build itself; the deterrent and the delegated
    /// governor's rescoring leave it alone. Always false with the gene off.
    pub(super) fn producer_zone_claim_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.industrial_zone_claims_the_producer_queue
            || Self::producer_zone_recovery_due(g, pid, g.player_city_ids(pid).len())
        {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return false;
        }
        let is_zone_build = match item {
            Item::District { district, .. } => g.district_family(*district) == "industrial_zone",
            Item::Building { building } => {
                *building == "workshop"
                    || g.rules
                        .buildings
                        .get(building)
                        .is_some_and(|spec| spec.replaces == Some(crate::name!("workshop")))
            }
            _ => false,
        };
        is_zone_build && g.can_produce(pid, cid, item)
    }

    /// Whether `head` at the front of `cid`'s queue is a Culture Theater
    /// building that [`Self::claim_culture_theater_buildings`] would
    /// immediately restore over `zone` later in the same turn. Yielding `cid`
    /// keeps the Theater building undisturbed and lets the empire's
    /// one-per-turn Industrial Zone claim go to the next producer city instead
    /// of ping-ponging back and forth on the same city.
    fn theater_building_would_reclaim(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        head: &Item,
        zone: &Item,
    ) -> bool {
        if !self.culture_theater_buildings_pass_the_claims {
            return false;
        }
        let Some(next) = self.culture_theater_building_next(g, pid, cid) else {
            return false;
        };
        let is_museum = |item: &Item| {
            matches!(item, Item::Building { building }
                if g.building_is_family(*building, crate::name!("art_museum"))
                    || g.building_is_family(*building, crate::name!("archaeological_museum")))
        };
        // `owns_dig_museum` counts a queued Archaeological Museum, so while it
        // sits at the head `dig_museum_bonus` drops to 0 and
        // `culture_theater_building_next` flips to Art Museum — only to flip
        // straight back to Archaeological Museum as soon as `zone` displaces
        // it (the exact Game 3 p4 Cuenca t129-133 loop).
        if next != *head && !(is_museum(&next) && is_museum(head)) {
            return false;
        }
        let head_turns = g.host_production_turns(cid, head).unwrap_or_else(|| {
            let remaining =
                g.item_cost_for_city(pid, cid, head) - g.item_invested_production(cid, head);
            remaining.max(0.0) / g.city_yields(cid).production.max(0.5)
        });
        self.culture_theater_building_opens(g, pid, cid, plan, head_turns)
            && self
                .culture_theater_building_passes(g, pid, cid, zone)
                .is_some()
    }

    /// Whether [`Self::claim_trade_district`] will immediately claim `cid`
    /// later in the same turn and overwrite `zone` (e.g. a Workshop or
    /// unstarted Industrial Zone). Skipping `cid` prevents the intra-turn
    /// `idle -> workshop -> commercial_hub/market` queue ping-pong observed in
    /// live Series 3 Game 4 (`p2` Groningen t150, t157, t158) and routes the
    /// empire's one-per-turn Industrial Zone claim to the next producer city.
    fn trade_district_would_reclaim(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        zone: &Item,
    ) -> bool {
        if !self.plays_planning_rules() || !self.trade_district_claims_open(g, pid) {
            return false;
        }
        let Some((claimed, kind, _)) = self.trade_claim_item(g, pid, cid, plan) else {
            return false;
        };
        claimed != *zone && self.trade_claim_may_pass(g, pid, cid, plan, zone, kind)
    }

    /// See the module: the most productive city the producer step names puts
    /// its Industrial Zone (or Workshop) at the head of its queue, idle or
    /// over a deferrable item. One claim a turn. Exact no-op with the gene
    /// off.
    pub(super) fn claim_producer_zone(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.industrial_zone_claims_the_producer_queue {
            return;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        let city_ids = g.player_city_ids(pid);
        let n_cities = city_ids.len();
        let settlers = self.counts(g, pid).settlers;
        let mut best: Option<(f64, f64, u32, Item)> = None;
        for cid in city_ids {
            let Some((zone, turns)) = self.producer_zone_claim_item(g, pid, cid, plan) else {
                continue;
            };
            if self.early_settler_floor_holds(g, pid, cid, plan)
                || self.trade_district_would_reclaim(g, pid, cid, plan, &zone)
            {
                continue;
            }
            match g.cities[&cid].queue.first() {
                Some(item) => {
                    if *item == zone
                        || self.deterrence_unit_holds(g, pid, item)
                        || self.bound_granary_holds(g, pid, cid, plan, item)
                        || self.idle_route_trader_holds(g, pid, cid, plan, item)
                        || self.charting_hull_holds(g, pid, cid, plan, item)
                        || self.backlog_builder_holds(g, pid, cid, plan, item)
                        || self.capped_aqueduct_holds(g, pid, cid, plan, item)
                        || self.trade_district_claim_holds(g, pid, cid, plan, item)
                        || self.theater_building_would_reclaim(g, pid, cid, plan, item, &zone)
                        || (self.plays_planning_rules()
                            && (self.capital_door_defender_holds(g, pid, cid, item)
                                || self.post_peace_defender_holds(g, pid, item)))
                        || Self::queued_wall_breaker(g, item)
                        || !Self::capped_aqueduct_may_defer(g, pid, cid, item, at_major_war)
                    {
                        continue;
                    }
                }
                // An idle city with a Settler due leaves its queue to the
                // Settler step: the city count is what the gate reads.
                None => {
                    if self.base.settler_due(g, pid, cid, n_cities, settlers) {
                        continue;
                    }
                }
            }
            // The most productive city first; then the quickest; then the
            // lowest id, so the claim is deterministic.
            let production = g.city_yields(cid).production;
            if best
                .as_ref()
                .is_none_or(|(old_production, old_turns, old_city, _)| {
                    (-production, turns, cid) < (-*old_production, *old_turns, *old_city)
                })
            {
                best = Some((production, turns, cid, zone));
            }
        }
        let Some((production, turns, cid, zone)) = best else {
            return;
        };
        let head = g.cities[&cid].queue.first().cloned();
        let name = g.cities[&cid].name.clone();
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: zone.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Cities, Decision,
                   "{name} claims its {} for its industry", Self::plain_item(&zone);
                   "industrial-zone-claims-the-producer-queue: {production:.0} Production, \
                    {turns:.1} turns, ahead of {}",
                   head.map_or_else(|| "an idle queue".to_string(), |item| format!(
                       "{} (it keeps its progress)", Self::plain_item(&item))));
        }
    }
}

#[cfg(test)]
mod tests;
